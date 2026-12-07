import AppKit
import Foundation
import SymairaUpdateCheck

/// The Settings ▸ Updates state: check, skip and install for the macOS app.
///
/// Checking and skipping are CoreKit's `AppUpdateChecker`. Installing is
/// CoreKit's `UpdateApplier`: it verifies the keyless cosign signature of the
/// release's `checksums.txt`, compares the DMG's SHA-256 with that file, copies
/// the app to `/Applications` and the model relaunches it. A copy managed by
/// Homebrew is never replaced in place; it gets a `brew upgrade` hint instead.
///
/// Nothing runs on its own except `checkOnLaunchIfEnabled`, which does nothing
/// unless the user switched "Check on Launch" on (default off).
@MainActor
final class AppUpdateModel: ObservableObject {
    static let shared = AppUpdateModel()

    nonisolated static let owner = "danieljustus"
    nonisolated static let repo = "symaira-eraseme"
    /// Prefix of the cosign files the release workflow attaches:
    /// `symeraseme_<version>_checksums.txt.sig` and `.pem`.
    nonisolated static let signatureArtifactName = "symeraseme"
    nonisolated static let skippedTagKey = "symeraseme.update.skippedTag"
    nonisolated static let preferencePrefix = "symeraseme.update"
    /// CoreKit selects the first asset whose name contains both strings. The
    /// app ships one DMG, `Symaira-EraseMe-<version>-macos.dmg`, so "macos" plus
    /// ".dmg" selects exactly it and never the `darwin_arm64` CLI archive.
    nonisolated static let assetOS = "macos"
    nonisolated static let assetArch = ".dmg"
    /// GUI apps start with a minimal PATH; cosign is usually a Homebrew tool.
    nonisolated static let toolDirectories = ["/opt/homebrew/bin", "/usr/local/bin"]

    @Published private(set) var status: AppUpdateStatus = .unknown
    @Published private(set) var isChecking = false
    @Published private(set) var isInstalling = false
    /// Set when an install was refused or failed; the reason and next step.
    @Published private(set) var installError: String?

    /// The version this app reports, or nil for a development build without a
    /// bundle version (update checks are off then).
    let currentVersion: String?
    let installMethod: InstallMethod
    private let checker: AppUpdateChecker
    private var preferences: UserDefaultsAutoUpdatePreferenceStore
    private let bundlePath: String

    init(
        defaults: UserDefaults = .standard,
        checker: UpdateChecker = UpdateChecker(owner: AppUpdateModel.owner, repo: AppUpdateModel.repo),
        bundlePath: String = Bundle.main.bundlePath,
        currentVersion: String? = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String
    ) {
        let prefs = UserDefaultsAutoUpdatePreferenceStore(
            keyPrefix: AppUpdateModel.preferencePrefix, defaults: defaults)
        preferences = prefs
        self.bundlePath = bundlePath
        self.currentVersion = currentVersion
        installMethod = UpdateApplier.detectInstallMethod(at: bundlePath)
        self.checker = AppUpdateChecker(
            checker: checker,
            store: UserDefaultsSkippedVersionStore(key: AppUpdateModel.skippedTagKey, defaults: defaults),
            currentVersion: { currentVersion ?? "" },
            autoPrefs: prefs)
    }

    // MARK: - Preference

    var autoCheckEnabled: Bool {
        get { preferences.autoCheckEnabled }
        set {
            objectWillChange.send()
            preferences.autoCheckEnabled = newValue
        }
    }

    /// False for a Homebrew-managed copy: it must be updated through Homebrew.
    var selfUpdateSupported: Bool {
        installMethod != .homebrew && UpdateApplier.isSelfUpdateSupported(installMethod)
    }

    /// Why Install is not offered, shown instead of the Install button.
    var selfUpdateBlockedNote: String {
        installMethod == .homebrew
            ? L("This copy is managed by Homebrew. Update it with brew upgrade.")
            : L("This copy cannot replace itself. Download the new version from the release page.")
    }

    // MARK: - Check and skip

    func checkForUpdates() async {
        guard currentVersion != nil, !isChecking, !isInstalling else { return }
        isChecking = true
        installError = nil
        defer { isChecking = false }
        await checker.checkForUpdate(force: true)
        status = checker.status
    }

    func checkOnLaunchIfEnabled() async {
        guard currentVersion != nil, preferences.autoCheckEnabled else { return }
        await checker.checkOnLaunchIfEnabled()
        status = checker.status
    }

    func skip(_ release: ReleaseInfo) {
        checker.skip(release)
        status = checker.status
    }

    func dismissInstallError() {
        installError = nil
    }

    // MARK: - Install

    /// The DMG the installer will download, or nil when the release has none.
    nonisolated static func installAsset(in release: ReleaseInfo) -> Asset? {
        release.assets.first { asset in
            let name = asset.name.lowercased()
            return !name.contains("checksums") && name.contains(assetOS) && name.contains(assetArch)
        }
    }

    nonisolated static func cosignConfig() -> CosignConfig {
        CosignConfig(repo: "\(owner)/\(repo)", binaryName: signatureArtifactName)
    }

    func install(_ release: ReleaseInfo) async {
        guard !isInstalling else { return }
        installError = nil
        guard selfUpdateSupported else {
            installError = selfUpdateBlockedNote
            return
        }
        guard Self.installAsset(in: release) != nil else {
            installError = L("This release has no app download. Install it from the release page.")
            return
        }
        Self.addToolDirectoriesToPath()
        isInstalling = true
        defer { isInstalling = false }
        let applier = UpdateApplier(
            os: Self.assetOS, arch: Self.assetArch, checkInstallMethod: true,
            binaryName: "Symaira EraseMe", cosignConfig: Self.cosignConfig())
        do {
            // ponytail: CoreKit installs into /Applications under the DMG's app
            // name; a copy run from elsewhere stays where it is. Move to
            // DeskUpdateModel-style in-place swap if users report that layout.
            let installed = try await applier.applyBundle(release: release, targetPath: bundlePath)
            try await Self.relaunch(installed)
            NSApplication.shared.terminate(nil)
        } catch let error as UpdateApplierError {
            installError = String(
                format: L("The update was not installed: %@"), error.errorDescription ?? String(describing: error))
        } catch {
            installError = String(format: L("The update was not installed: %@"), error.localizedDescription)
        }
    }

    /// Makes a Homebrew-installed cosign reachable for CoreKit's verifier.
    nonisolated static func addToolDirectoriesToPath() {
        let current = ProcessInfo.processInfo.environment["PATH"] ?? "/usr/bin:/bin:/usr/sbin:/sbin"
        let parts = current.split(separator: ":").map(String.init)
        let missing = toolDirectories.filter { !parts.contains($0) }
        guard !missing.isEmpty else { return }
        setenv("PATH", (parts + missing).joined(separator: ":"), 1)
    }

    private static func relaunch(_ appURL: URL) async throws {
        let configuration = NSWorkspace.OpenConfiguration()
        configuration.createsNewApplicationInstance = true
        configuration.activates = true
        _ = try await NSWorkspace.shared.openApplication(at: appURL, configuration: configuration)
    }
}
