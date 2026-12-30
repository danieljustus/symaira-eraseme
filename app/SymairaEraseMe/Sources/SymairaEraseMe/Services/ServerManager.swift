import AppKit
import Foundation
import Combine
import Darwin
import SymairaCLIRunner
import SymairaToolKit
import SymairaDaemonKit

/// Well-known Homebrew binary prefixes. GUI apps do not inherit a shell
/// PATH, so these are scanned explicitly (mirrors BinaryLocator's own
/// extra-directory list).
private let homebrewBinDirectories = ["/opt/homebrew/bin", "/usr/local/bin"]

/// Manages spawning/stopping the `symeraseme mcp` subprocess.
@MainActor
final class ServerManager: ObservableObject {
    @Published var isRunning = false
    @Published var pid: Int32?
    @Published var lastError: String?

    /// Configurable binary path (empty = auto-detect).
    @Published var binaryPath: String {
        didSet { defaults.set(binaryPath, forKey: "symeraseme_binary_path") }
    }

    /// Data directory configured by the backend when no override is set.
    nonisolated static let defaultDataDir = "~/.local/share/symeraseme"

    /// Configurable data directory.
    @Published var dataDir: String {
        didSet { defaults.set(dataDir, forKey: "symeraseme_data_dir") }
    }

    /// Configurable Anthropic API key, persisted in the Keychain (never in
    /// `UserDefaults`, which is a plain-text plist).
    @Published var anthropicKey: String {
        didSet { persistAnthropicKey() }
    }

    /// User-facing Keychain problem for the API key; never contains the key.
    @Published var apiKeyStorageError: String?

    /// Server host.
    @Published var host: String {
        didSet { defaults.set(host, forKey: "symeraseme_host") }
    }

    /// Server port.
    @Published var port: Int {
        didSet { defaults.set(port, forKey: "symeraseme_port") }
    }

    /// Most recent stderr line from the server subprocess, for surfacing actionable diagnostics.
    @Published var lastStderrLine: String?

    /// Single source of truth for MCP server reachability. Both the sidebar
    /// footer and the Settings connection section read this, so the two
    /// indicators can never contradict each other.
    @Published var mcpReachable = false

    /// Full reachability result, so the UI can tell a rejected token from an
    /// offline server instead of calling both "offline" (#1402).
    @Published var mcpConnectionStatus: ConnectionStatus = .unreachable

    /// True until the engine answers, fails or takes too long. These seconds
    /// are a start, not an outage, so no page has to report one.
    @Published private(set) var isStarting: Bool

    /// Name and address of the user, kept by the same binary and data directory.
    private(set) lazy var identity = IdentityStore { [unowned self] in try await runCommand($0) }

    /// The account that sends the requests, kept the same way.
    private(set) lazy var mailAccount = MailAccountStore { [unowned self] in
        try await runCommand($0, stdin: $1, timeout: $2)
    }

    typealias Probe = @MainActor () async -> ConnectionStatus
    private let probe: Probe
    private let startTimeout: Duration

    private let supervisor = DaemonSupervisor()
    private let apiKeyStore: APIKeyStore
    private let defaults: UserDefaults
    private let resourceURL: URL?
    private let executableURL: URL?
    private var reachabilityTask: Task<Void, Never>?
    private var autoStartAttempted = false

    /// Address used when nothing valid is persisted.
    nonisolated static let defaultHost = "127.0.0.1"
    nonisolated static let defaultPort = 8000

    init(
        resourceURL: URL? = Bundle.main.resourceURL,
        executableURL: URL? = Bundle.main.executableURL,
        apiKeyStore: APIKeyStore = KeychainAPIKeyStore(),
        defaults: UserDefaults = .standard,
        startsAutomatically: Bool = false,
        startTimeout: Duration = .seconds(30),
        probe: @escaping Probe = { await MCPClient.shared.ping() }
    ) {
        self.isStarting = startsAutomatically
        self.startTimeout = startTimeout
        self.probe = probe
        self.resourceURL = resourceURL
        self.executableURL = executableURL
        self.apiKeyStore = apiKeyStore
        self.defaults = defaults
        self.binaryPath = defaults.string(forKey: "symeraseme_binary_path") ?? ""
        self.dataDir = defaults.string(forKey: "symeraseme_data_dir") ?? ""
        let apiKey = APIKeyMigration.load(store: apiKeyStore, defaults: defaults)
        self.anthropicKey = apiKey.key
        self.apiKeyStorageError = apiKey.storageError
        self.host = Self.validatedHost(defaults.string(forKey: "symeraseme_host"))
        self.port = Self.validatedPort(defaults.object(forKey: "symeraseme_port") as? Int)

        // Point the client at the address the UI shows and the server starts
        // on, so the reachability poller never pings a stale default.
        MCPClient.configuredHost = host
        MCPClient.configuredPort = port

        setupSupervisor()
        observeTermination()
        startReachabilityPolling()
    }

    /// Stop the server this manager launched when the app quits; otherwise
    /// the child is orphaned (PPID 1) and keeps the port bound.
    private func observeTermination() {
        NotificationCenter.default.addObserver(
            forName: NSApplication.willTerminateNotification, object: nil, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated { self?.stopForTermination() }
        }
    }

    /// Terminate the launched child and wait briefly for it to exit, falling
    /// back to SIGKILL. A no-op unless this manager started a process.
    func stopForTermination() {
        reachabilityTask?.cancel()
        guard let pid else { return }
        supervisor.stop()
        let deadline = Date().addingTimeInterval(1.5)
        while Date() < deadline, kill(pid, 0) == 0 {
            Thread.sleep(forTimeInterval: 0.05)
        }
        if kill(pid, 0) == 0 { kill(pid, SIGKILL) }
    }

    /// Start the server once at app launch unless one is already running or
    /// reachable (including an externally managed server). Safe to call from
    /// every window; only the first call acts.
    func autoStartIfNeeded() async {
        guard !autoStartAttempted else { return }
        autoStartAttempted = true
        await startAndWait()
    }

    /// Starts the engine unless one already answers, then waits for its first
    /// answer. The shared poller asks only every ten seconds, and until then
    /// every page would call a healthy start unreachable.
    func startAndWait() async {
        isStarting = true
        defer { isStarting = false }
        guard !isRunning, await refreshReachability() == .unreachable else { return }
        start()
        let deadline = ContinuousClock.now + startTimeout
        while lastError == nil, ContinuousClock.now < deadline, !Task.isCancelled {
            if await refreshReachability() != .unreachable { return }
            try? await Task.sleep(for: .milliseconds(200))
        }
    }

    /// Writes the edited key to the Keychain. A failed save keeps the key in
    /// memory for this session and never falls back to `UserDefaults`.
    private func persistAnthropicKey() {
        do {
            if anthropicKey.isEmpty {
                try apiKeyStore.delete()
            } else {
                try apiKeyStore.save(anthropicKey)
            }
            // The Keychain is authoritative now; drop any plain-text copy.
            defaults.removeObject(forKey: APIKeyMigration.legacyDefaultsKey)
            apiKeyStorageError = nil
        } catch {
            apiKeyStorageError = anthropicKey.isEmpty
                ? APIKeyMigration.deleteFailureMessage(error)
                : APIKeyMigration.saveFailureMessage(error)
        }
    }

    /// Shared reachability poller. Runs for the app's lifetime; every
    /// indicator (sidebar footer, Settings Connection section) derives from
    /// `mcpReachable`, so there is exactly one source of truth.
    private func startReachabilityPolling() {
        reachabilityTask = Task { [weak self] in
            while !Task.isCancelled {
                guard let self else { return }
                await self.refreshReachability()
                try? await Task.sleep(for: .seconds(10))
            }
        }
    }

    /// Ping the MCP server and publish the result to `mcpReachable`.
    /// Returns the raw status so callers can distinguish an auth rejection
    /// from a transport failure in their error text.
    @discardableResult
    func refreshReachability() async -> ConnectionStatus {
        let status = await probe()
        mcpConnectionStatus = status
        mcpReachable = (status == .connected)
        return status
    }

    private func setupSupervisor() {
        supervisor.onLog = { [weak self] logLine in
            guard logLine.isError else { return }
            Task { @MainActor [weak self] in
                self?.lastStderrLine = logLine.text
            }
        }

        supervisor.onStateChange = { [weak self] newState in
            Task { @MainActor [weak self] in
                guard let self else { return }
                switch newState {
                case .stopped:
                    self.isRunning = false
                    self.pid = nil
                case .starting:
                    self.isRunning = false
                    self.pid = nil
                    self.lastStderrLine = nil
                case .running(let pid):
                    self.isRunning = true
                    self.pid = pid
                case .failed(let error):
                    self.isRunning = false
                    self.pid = nil
                    // Surface the last stderr line so the user can diagnose the failure
                    self.lastError = Self.failureMessage(stderr: self.lastStderrLine, error: error)
                }
            }
        }
    }

    /// Start the MCP server subprocess.
    func start() {
        guard !isRunning else { return }
        lastError = nil
        lastStderrLine = nil

        guard Self.isValidHost(host) else {
            lastError = String(format: L("Invalid server host \"%@\". Enter an IPv4/IPv6 address or a hostname in Settings."), host)
            return
        }
        guard Self.isValidPort(port) else {
            lastError = String(format: L("Invalid server port %d. Enter a port between 1 and 65535 in Settings."), port)
            return
        }

        let plan = resolveLaunchPlan()
        guard let executable = plan.executable else {
            lastError = Self.startFailureMessage(refusals: plan.refusals)
            return
        }
        let arguments = plan.arguments

        // Set up environment. Expand `~` once so the backend and the
        // Swift client address the same token/database directory.
        let resolvedDataDir = dataDir.isEmpty ? nil : (dataDir as NSString).expandingTildeInPath
        let env = Self.serverEnvironment(
            dataDir: resolvedDataDir,
            anthropicKey: anthropicKey,
            parentPID: ProcessInfo.processInfo.processIdentifier
        )

        // Update MCPClient with configured host/port
        MCPClient.configuredHost = host
        MCPClient.configuredPort = port
        // The server writes its per-run bearer token to <data_dir>/mcp_token;
        // the client must read the token from the SAME directory, otherwise
        // every request is rejected as unauthenticated while the UI blames
        // reachability. Assigned here (not just lazily at first access) so a
        // later Data Directory change takes effect without relaunching.
        if let resolvedDataDir {
            MCPClient.configuredDataDir = resolvedDataDir
        }

        Task.detached { [supervisor, executable, arguments, env] in
            _ = supervisor.start(executable: executable, arguments: arguments, environment: env)
        }
    }

    /// Stop the MCP server subprocess.
    func stop() {
        supervisor.stop()
    }

    /// Runs one command of the server's binary on the server's data directory.
    /// A secret goes into `stdin`, never into `arguments`.
    func runCommand(_ arguments: [String], stdin: Data? = nil, timeout: Double? = nil) async throws -> CLIResult {
        let plan = resolveLaunchPlan()
        guard let executable = plan.executable else {
            throw CLIRunnerError.binaryNotFound(tool: "symeraseme")
        }
        let environment = dataDir.isEmpty
            ? [:] : ["SYMERASEME_DATA_DIR": (dataDir as NSString).expandingTildeInPath]
        return try await CLIRunner().run(
            executable, arguments: arguments, stdin: stdin, timeout: timeout, environment: environment)
    }

    // MARK: - Launch-plan resolution

    /// How to launch the server, or why no launch was possible.
    private struct LaunchPlan {
        let executable: URL?
        let arguments: [String]
        /// Human-readable reasons candidates were refused; empty when a
        /// usable executable was found.
        let refusals: [String]
    }

    /// Resolve the executable and arguments for `symeraseme mcp`.
    ///
    /// Discovery order:
    /// 1. User-configured Binary Path — always honoured when executable.
    /// 2. The binary bundled in the app's MacOS directory (with Helpers and
    ///    Resources fallbacks for older app bundles).
    /// 3. A sibling binary from the local Swift Package Manager build.
    /// 4. Homebrew/PATH, using BinaryLocator's strict check followed by the
    ///    app's safe Homebrew-compatible directory scan.
    ///
    /// There is deliberately no Python or `uv` fallback. The bundled Rust backend is
    /// self-contained and does not select a legacy runtime.
    private func resolveLaunchPlan() -> LaunchPlan {
        let mcpArguments = ["mcp", "--host", host, "--port", "\(port)"]

        // 1. User-configured path — unchanged, always honoured.
        if !binaryPath.isEmpty, FileManager.default.isExecutableFile(atPath: binaryPath) {
            return LaunchPlan(executable: URL(fileURLWithPath: binaryPath), arguments: mcpArguments, refusals: [])
        }

        // 2. A released app carries the matching Rust server in Contents/MacOS.
        if let path = Self.bundledBinaryPath(resourceURL: resourceURL) {
            return LaunchPlan(executable: URL(fileURLWithPath: path), arguments: mcpArguments, refusals: [])
        }

        // 3. The build script places a development Rust binary next to the
        //    Swift executable so `swift run` remains self-contained.
        if let path = Self.developmentBinaryPath(executableURL: executableURL) {
            return LaunchPlan(executable: URL(fileURLWithPath: path), arguments: mcpArguments, refusals: [])
        }

        var refusals: [String] = []

        // 4. Direct binary: strict locator first, then the relaxed
        //    Homebrew/PATH scan.
        if let path = findInPATH("symeraseme") {
            return LaunchPlan(executable: URL(fileURLWithPath: path), arguments: mcpArguments, refusals: [])
        }
        for directory in Self.scanDirectories() {
            if let diagnostic = Self.candidateRefusalDiagnostic(directory: directory, binaryName: "symeraseme") {
                refusals.append(diagnostic)
            }
        }

        return LaunchPlan(executable: nil, arguments: [], refusals: refusals)
    }

    /// Shared discovery: strict `BinaryLocator` first, then a relaxed scan
    /// of the Homebrew prefixes and PATH.
    ///
    /// `BinaryLocator` rejects any group-writable directory (e.g.
    /// `/opt/homebrew/bin`, mode 775, owned by the current user), which is
    /// the stock Homebrew layout — so the relaxed scan below fixes
    /// Homebrew installs without loosening appkit itself.
    private func findInPATH(_ name: String) -> String? {
        if let located = BinaryLocator().locate(name) {
            return located.url.path
        }
        for directory in Self.scanDirectories() {
            let candidate = URL(fileURLWithPath: directory).appendingPathComponent(name).path
            if FileManager.default.isExecutableFile(atPath: candidate),
               Self.isAcceptableExecutableDirectory(directory) {
                return candidate
            }
        }
        return nil
    }

    /// Return the bundled Rust server from the standard nested-code directory.
    /// The Resources location remains a compatibility fallback for older apps.
    nonisolated static func bundledBinaryPath(resourceURL: URL?) -> String? {
        guard let resourceURL else { return nil }
        let contentsURL = resourceURL.deletingLastPathComponent()
        let candidates = [
            contentsURL.appendingPathComponent("MacOS/symeraseme").path,
            contentsURL.appendingPathComponent("Helpers/symeraseme").path,
            resourceURL.appendingPathComponent("symeraseme").path,
        ]
        return candidates.first { FileManager.default.isExecutableFile(atPath: $0) }
    }

    /// Return the Rust server produced next to the Swift executable by the
    /// local SPM build script. This keeps `swift run` useful without Homebrew.
    nonisolated static func developmentBinaryPath(executableURL: URL?) -> String? {
        guard let executableURL else { return nil }
        let path = executableURL.deletingLastPathComponent()
            .appendingPathComponent("symeraseme").path
        return FileManager.default.isExecutableFile(atPath: path) ? path : nil
    }

    // MARK: - Testable pure helpers

    /// Whether `host` is an IPv4/IPv6 literal or an RFC 1123 hostname.
    /// Bare numerals such as "0" are rejected (the last label of a hostname
    /// must contain a letter).
    nonisolated static func isValidHost(_ host: String) -> Bool {
        guard !host.isEmpty, host.utf8.count <= 253 else { return false }
        var v4 = in_addr()
        var v6 = in6_addr()
        if inet_pton(AF_INET, host, &v4) == 1 || inet_pton(AF_INET6, host, &v6) == 1 {
            return true
        }
        let labels = host.split(separator: ".", omittingEmptySubsequences: false)
        for label in labels {
            guard (1...63).contains(label.utf8.count),
                  label.first != "-", label.last != "-",
                  label.allSatisfy({ $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-") })
            else { return false }
        }
        return labels.last?.contains(where: \.isLetter) == true
    }

    /// Environment overrides for the launched server. `SYMERASEME_MCP_PARENT_PID`
    /// names this app so the server shuts itself down when the app ends in any
    /// way the willTerminate observer cannot cover (SIGTERM, crash, kill) —
    /// otherwise the orphaned server keeps the port and its token valid (#1322).
    nonisolated static func serverEnvironment(
        dataDir: String?, anthropicKey: String, parentPID: Int32
    ) -> [String: String] {
        var env = [String: String]()
        if let dataDir {
            env["SYMERASEME_DATA_DIR"] = dataDir
        }
        if !anthropicKey.isEmpty {
            env["ANTHROPIC_API_KEY"] = anthropicKey
        }
        env["SYMERASEME_MCP_PARENT_PID"] = String(parentPID)
        return env
    }

    nonisolated static func isValidPort(_ port: Int) -> Bool {
        (1...65535).contains(port)
    }

    /// A persisted host if valid, else the default.
    nonisolated static func validatedHost(_ host: String?) -> String {
        let trimmed = host?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        return isValidHost(trimmed) ? trimmed : defaultHost
    }

    /// A persisted port if in range, else the default.
    nonisolated static func validatedPort(_ port: Int?) -> Int {
        if let port, isValidPort(port) { return port }
        return defaultPort
    }

    /// Compose the failure banner message for a failed server transition.
    /// Returns the stderr text followed by the error when stderr is
    /// non-empty, otherwise the error alone.
    nonisolated static func failureMessage(stderr: String?, error: String) -> String {
        if let stderr, !stderr.isEmpty {
            return "\(stderr)\n\(error)"
        }
        return error
    }

    /// Compose the "no usable CLI" banner when discovery refused every
    /// candidate.
    nonisolated static func startFailureMessage(refusals: [String]) -> String {
        if refusals.isEmpty {
            return L("Could not find the symeraseme CLI. Install the self-contained binary via Homebrew or set the Binary Path in Settings.")
        }
        return String(format: L("Could not start the symeraseme server — no usable CLI found:\n%@"), refusals.joined(separator: "\n"))
    }

    /// Directories scanned by the relaxed fallback: the well-known
    /// Homebrew prefixes followed by PATH entries (deduplicated).
    nonisolated static func scanDirectories() -> [String] {
        let pathEntries = (ProcessInfo.processInfo.environment["PATH"] ?? "")
            .split(separator: ":")
            .map(String.init)
            .filter { !$0.isEmpty }
        var seen = Set<String>()
        return (homebrewBinDirectories + pathEntries).filter { seen.insert($0).inserted }
    }

    /// Relaxed, still-safe acceptance rule for executable directories.
    ///
    /// A directory is acceptable when it is owned by root or the current
    /// user and is not world-writable; group-writable is tolerated only
    /// when the owner is the current user (the standard Homebrew layout,
    /// `/opt/homebrew/bin` is 775 owned by the installing user).
    /// `BinaryLocator`'s strict check in appkit rejects group-writable
    /// directories outright, which is why this relaxed rule lives here and
    /// is applied only to the Homebrew-prefix/PATH fallbacks.
    nonisolated static func isAcceptableExecutableDirectory(_ path: String) -> Bool {
        directoryRefusalReason(path) == nil
    }

    /// Human-readable reason a directory failed the acceptance rule, or
    /// nil when it is acceptable.
    nonisolated static func directoryRefusalReason(_ path: String) -> String? {
        var statBuf = stat()
        guard stat(path, &statBuf) == 0 else { return L("directory does not exist") }
        let owner = statBuf.st_uid
        let mode = statBuf.st_mode
        let currentUser = getuid()
        if (mode & S_IWOTH) != 0 {
            return L("world-writable")
        }
        if owner != 0 && owner != currentUser {
            return (mode & S_IWGRP) != 0
                ? L("group-writable, owner not current user")
                : L("owner is not root or the current user")
        }
        return nil
    }

    /// Build the diagnostic line for a refused candidate directory, or nil
    /// when the directory holds no executable with `binaryName` or is
    /// acceptable.
    nonisolated static func candidateRefusalDiagnostic(directory: String, binaryName: String) -> String? {
        let candidate = URL(fileURLWithPath: directory).appendingPathComponent(binaryName).path
        guard FileManager.default.isExecutableFile(atPath: candidate) else { return nil }
        guard let reason = directoryRefusalReason(directory) else { return nil }
        return String(format: L("found %@ but directory not accepted (%@)"), candidate, reason)
    }

}
