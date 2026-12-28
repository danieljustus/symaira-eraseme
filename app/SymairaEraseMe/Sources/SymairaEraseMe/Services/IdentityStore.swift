import Foundation
import SymairaCLIRunner

/// The encrypted identity profile, read and written with `show-profile` and
/// `init-profile`. The command owns the key and the file. The MCP server has no
/// tool for either: an agent must not read or replace the identity.
@MainActor
final class IdentityStore: ObservableObject {
    enum State: Equatable {
        case unknown
        case missing
        case ready(IdentityProfile)
        /// A profile exists but cannot be read, for example without its key.
        case unreadable(String)
    }

    typealias Command = @MainActor (_ arguments: [String]) async throws -> CLIResult

    @Published private(set) var state: State = .unknown
    private let command: Command

    var hasDetails: Bool {
        if case .ready = state { return true }
        return false
    }

    init(command: @escaping Command) {
        self.command = command
    }

    func load() async {
        do {
            let result = try await command(["show-profile", "--output", "json"])
            if result.exitCode == 0 {
                state = .ready(try JSONDecoder().decode(IdentityProfile.self, from: result.stdout))
            } else if result.stderrText == "identity: profile not found" {
                state = .missing
            } else {
                state = .unreadable(result.stderrText)
            }
        } catch {
            state = .unreadable(error.localizedDescription)
        }
    }

    /// What to do about a profile that cannot be read, nil when the reason is
    /// another one. The command never overwrites such a profile.
    nonisolated static func advice(for reason: String) -> String? {
        let isAbout = { (errors: [String]) in errors.contains { reason.hasPrefix("identity: " + $0) } }
        if isAbout(["profile corrupt", "legacy v0 profile"]) {
            return L("They belong to another key, for example from another Mac, or the file is damaged or from a very old version. Nothing was changed. To start over, save your details again: the app then names the file to move away first.")
        }
        if isAbout(["keychain access", "read profile", "stat profile"]) {
            return L("The key or the file is not accessible. If macOS asks for access, allow it and try again.")
        }
        return nil
    }

    /// Returns why nothing was saved, or nil. Other details of an existing
    /// profile stay, and an unreadable one is refused by the command.
    func save(fullName: String, email: String) async -> String? {
        do {
            let result = try await command(["init-profile", "--full-name=\(fullName)", "--email=\(email)"])
            guard result.exitCode == 0 else {
                return result.stderrText == "invalid email address"
                    ? L("Enter a valid email address.") : result.stderrText
            }
        } catch {
            return error.localizedDescription
        }
        await load()
        return nil
    }
}
