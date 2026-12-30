import Foundation
import SymairaCLIRunner

/// What `mail-account show` reports. It never holds a password.
struct MailAccount: Decodable, Equatable {
    /// `environment` or `account`.
    let source: String
    let host: String?
    let port: Int?
    /// `tls`, `starttls` or `none`.
    let encryption: String?
    let username: String?
    let from: String?
    /// `keychain`, `reference` or `environment`.
    let password: String?

    var comesFromEnvironment: Bool { source == "environment" }
}

/// The account that sends the requests, read and written with `mail-account`.
/// The command owns the file and the keychain entry. A password passes through
/// to its standard input and is kept nowhere here. The MCP server has no tool
/// for any of this.
@MainActor
final class MailAccountStore: ObservableObject {
    enum State: Equatable {
        case unknown
        case missing
        case ready(MailAccount)
        /// Settings exist but cannot be read, for example a broken file.
        case unreadable(String)
    }

    struct TestOutcome: Equatable {
        let sent: Bool
        let message: String
        /// The server's answer, when the test failed.
        var detail: String?
    }

    typealias Command = @MainActor (_ arguments: [String], _ stdin: Data?, _ timeout: Double?) async throws -> CLIResult

    /// The command waits up to 30 seconds for each answer of the server.
    nonisolated static let testTimeout: Double = 180

    @Published private(set) var state: State = .unknown
    private let command: Command

    var account: MailAccount? {
        if case .ready(let account) = state { return account }
        return nil
    }

    init(command: @escaping Command) {
        self.command = command
    }

    /// Whether executing has to ask for an account first. Another server has
    /// its own environment, which the app cannot see, so it is never blocked.
    nonisolated static func blocksExecution(serverPID: Int32?, state: State) -> Bool {
        serverPID != nil && state == .missing
    }

    func load() async {
        do {
            let result = try await command(["mail-account", "show", "--output", "json"], nil, nil)
            guard result.exitCode == 0 else {
                state = .unreadable(result.stderrText)
                return
            }
            struct Source: Decodable { let source: String }
            if try JSONDecoder().decode(Source.self, from: result.stdout).source == "none" {
                state = .missing
            } else {
                state = .ready(try JSONDecoder().decode(MailAccount.self, from: result.stdout))
            }
        } catch {
            state = .unreadable(error.localizedDescription)
        }
    }

    /// Returns why nothing was saved, or nil. An empty password keeps the
    /// stored one, which the command allows only for the same server and user.
    func save(host: String, port: String, username: String, from: String, password: String) async -> String? {
        var arguments = ["mail-account", "set", "--host=\(host)", "--port=\(port)", "--username=\(username)"]
        if !from.isEmpty { arguments.append("--from=\(from)") }
        var input: Data?
        if !password.isEmpty {
            arguments.append("--password-stdin")
            input = Data((password + "\n").utf8)
        }
        do {
            let result = try await command(arguments, input, nil)
            guard result.exitCode == 0 else { return Self.explain(result.stderrText) }
        } catch {
            return error.localizedDescription
        }
        await load()
        return nil
    }

    func sendTest() async -> TestOutcome {
        struct Report: Decodable {
            let sent: Bool
            let to: String
            let reason: String?
            let detail: String
        }
        let failed = L("The server did not accept the test mail.")
        do {
            let result = try await command(
                ["mail-account", "test", "--output", "json"], nil, Self.testTimeout)
            guard let report = try? JSONDecoder().decode(Report.self, from: result.stdout) else {
                return TestOutcome(sent: false, message: failed, detail: result.stderrText)
            }
            if report.sent {
                return TestOutcome(
                    sent: true,
                    message: String(format: L("Test mail sent to %@. Check the inbox."), report.to))
            }
            return TestOutcome(sent: false, message: Self.message(forReason: report.reason), detail: report.detail)
        } catch {
            return TestOutcome(sent: false, message: failed, detail: error.localizedDescription)
        }
    }

    /// Returns why nothing was removed, or nil.
    func remove() async -> String? {
        do {
            let result = try await command(["mail-account", "remove", "--output", "json"], nil, nil)
            guard result.exitCode == 0 else { return result.stderrText }
        } catch {
            return error.localizedDescription
        }
        await load()
        return nil
    }

    nonisolated static func message(forReason reason: String?) -> String {
        switch reason {
        case "auth":
            return L("The server rejected the user name or password. Several providers need an app password instead of the account password.")
        case "unreachable":
            return L("The server cannot be reached. Check the server name, the port and the internet connection.")
        case "tls":
            return L("No secure connection could be set up. Check the port.")
        case "sender":
            return L("The server does not accept this sender address.")
        case "timeout":
            return L("The server did not answer in time.")
        default:
            return L("The server did not accept the test mail.")
        }
    }

    /// The command's refusals the sheet can cause, in the app's words.
    private nonisolated static func explain(_ reason: String) -> String {
        if reason.hasPrefix("--from must") {
            return L("Enter a valid sender address. It is required when the user name is not an email address.")
        }
        if reason.hasPrefix("a password is required") {
            return L("Enter the password. The stored one is kept only for the same server and user name.")
        }
        if reason.hasPrefix("--port must") {
            return L("Enter a port between 1 and 65535.")
        }
        return reason
    }
}
