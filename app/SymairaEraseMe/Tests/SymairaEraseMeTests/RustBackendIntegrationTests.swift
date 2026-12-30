import XCTest
import Darwin
@testable import SymairaEraseMe

final class RustBackendIntegrationTests: XCTestCase {
    /// In-memory Keychain stand-in so the test never touches the real one.
    private final class InMemoryAPIKeyStore: APIKeyStore, @unchecked Sendable {
        private var value: String?
        func read() throws -> String? { value }
        func save(_ value: String) throws { self.value = value }
        func delete() throws { value = nil }
    }

    @MainActor
    func testExplicitRustBinaryLaunchAuthToolsAndShutdown() async throws {
        guard let binary = ProcessInfo.processInfo.environment["SYMERASEME_RUST_TEST_BINARY"],
              FileManager.default.isExecutableFile(atPath: binary) else {
            throw XCTSkip("Set SYMERASEME_RUST_TEST_BINARY to an executable Rust shadow binary")
        }
        XCTAssertEqual(URL(fileURLWithPath: binary).lastPathComponent, "symeraseme-rust")

        try await exerciseBackend(binary: binary, resourceURL: nil)
    }

    /// Gives every backend this process starts a test key and an empty profile
    /// folder. Without them it falls back to the profile of whoever runs the
    /// tests, and macOS asks that person for the real Keychain key.
    private func isolateIdentity(in dataDir: URL) {
        let environment = [
            "SYMERASEME_IDENTITY_MASTER_KEY": String(repeating: "ab", count: 32),
            "SYMERASEME_CONFIG_DIR": dataDir.appendingPathComponent("no-config", isDirectory: true).path,
        ]
        for (name, value) in environment { setenv(name, value, 1) }
        addTeardownBlock { for name in environment.keys { unsetenv(name) } }
    }

    /// The two texts and the JSON the app relies on come from this command.
    @MainActor
    func testIdentityProfileThroughTheRealCommand() async throws {
        guard let binary = ProcessInfo.processInfo.environment["SYMERASEME_RUST_TEST_BINARY"],
              FileManager.default.isExecutableFile(atPath: binary) else {
            throw XCTSkip("Set SYMERASEME_RUST_TEST_BINARY to an executable Rust shadow binary")
        }
        let suite = TestDefaultsSuite("com.symaira.eraseme.identity-test")
        let dataDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("symeraseme-identity-\(UUID().uuidString)", isDirectory: true)
        isolateIdentity(in: dataDir)
        defer {
            suite.remove()
            try? FileManager.default.removeItem(at: dataDir)
        }
        let manager = ServerManager(
            resourceURL: nil, executableURL: nil, apiKeyStore: InMemoryAPIKeyStore(), defaults: suite.defaults)
        manager.binaryPath = binary
        manager.dataDir = dataDir.path

        await manager.identity.load()
        XCTAssertEqual(manager.identity.state, .missing)
        let invalid = await manager.identity.save(fullName: "Jane Doe", email: "nowhere")
        XCTAssertEqual(invalid, L("Enter a valid email address."))
        let error = await manager.identity.save(fullName: "Jane Doe", email: "jane@example.invalid")
        XCTAssertNil(error)
        guard case .ready(let details) = manager.identity.state else {
            return XCTFail("\(manager.identity.state)")
        }
        XCTAssertEqual(details.fullName, "Jane Doe")
        XCTAssertEqual(details.email, "jane@example.invalid")

        setenv("SYMERASEME_IDENTITY_MASTER_KEY", String(repeating: "cd", count: 32), 1)
        let refused = await manager.identity.save(fullName: "Someone Else", email: "else@example.invalid")
        XCTAssertNotNil(refused, "a profile that cannot be read must stay")
        setenv("SYMERASEME_IDENTITY_MASTER_KEY", String(repeating: "ab", count: 32), 1)
        await manager.identity.load()
        XCTAssertEqual(manager.identity.state, .ready(details))
    }

    /// The JSON and the refusals the app relies on come from this command. Only
    /// a secret reference is stored, so no keychain is involved.
    @MainActor
    func testMailAccountThroughTheRealCommand() async throws {
        guard let binary = ProcessInfo.processInfo.environment["SYMERASEME_RUST_TEST_BINARY"],
              FileManager.default.isExecutableFile(atPath: binary) else {
            throw XCTSkip("Set SYMERASEME_RUST_TEST_BINARY to an executable Rust shadow binary")
        }
        let suite = TestDefaultsSuite("com.symaira.eraseme.mail-test")
        let dataDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("symeraseme-mail-\(UUID().uuidString)", isDirectory: true)
        isolateIdentity(in: dataDir)
        // A developer's own variables would take precedence over the account
        // under test, and "test" would then connect to their real server.
        let inherited = ProcessInfo.processInfo.environment.filter { $0.key.hasPrefix("SYMERASEME_SMTP_") }
        for name in inherited.keys { unsetenv(name) }
        setenv("SYMERASEME_TEST_MAIL_SECRET", "dummy-mail-password", 1)
        defer {
            for (name, value) in inherited { setenv(name, value, 1) }
            unsetenv("SYMERASEME_TEST_MAIL_SECRET")
            suite.remove()
            try? FileManager.default.removeItem(at: dataDir)
        }
        let manager = ServerManager(
            resourceURL: nil, executableURL: nil, apiKeyStore: InMemoryAPIKeyStore(), defaults: suite.defaults,
            probe: { .unreachable })
        manager.binaryPath = binary
        manager.dataDir = dataDir.path
        let mail = manager.mailAccount

        await mail.load()
        XCTAssertEqual(mail.state, .missing)
        let port = try Self.freePort()
        let set = try await manager.runCommand([
            "mail-account", "set", "--host=127.0.0.1", "--port=\(port)", "--username=jane@example.invalid",
            "--password-ref=env://SYMERASEME_TEST_MAIL_SECRET",
        ])
        XCTAssertEqual(set.exitCode, 0, set.stderrText)
        await mail.load()
        XCTAssertEqual(mail.account?.password, "reference")
        XCTAssertEqual(mail.account?.encryption, "starttls")

        // Nobody listens there.
        let test = await mail.sendTest()
        XCTAssertFalse(test.sent)
        XCTAssertEqual(test.message, MailAccountStore.message(forReason: "unreachable"), test.detail ?? "")

        let refused = await mail.save(
            host: "smtp.example.invalid", port: "587", username: "jane@example.invalid", from: "", password: "")
        XCTAssertEqual(refused, L("Enter the password. The stored one is kept only for the same server and user name."))
        let changed = await mail.save(
            host: "127.0.0.1", port: "465", username: "jane@example.invalid", from: "", password: "")
        XCTAssertNil(changed)
        XCTAssertEqual(mail.account?.encryption, "tls")

        let removed = await mail.remove()
        XCTAssertNil(removed)
        XCTAssertEqual(mail.state, .missing)
    }

    @MainActor
    func testDefaultBundledRustLaunchAuthToolsAndShutdown() async throws {
        guard let bundle = ProcessInfo.processInfo.environment["SYMERASEME_RUST_TEST_APP_BUNDLE"] else {
            throw XCTSkip("Set SYMERASEME_RUST_TEST_APP_BUNDLE to the staged Rust app")
        }
        let app = URL(fileURLWithPath: bundle, isDirectory: true)
        let resources = app.appendingPathComponent("Contents/Resources", isDirectory: true)
        let binary = app.appendingPathComponent("Contents/MacOS/symeraseme").path
        XCTAssertTrue(FileManager.default.isExecutableFile(atPath: binary))
        XCTAssertFalse(FileManager.default.fileExists(atPath:
            app.appendingPathComponent("Contents/MacOS/symeraseme-go").path))
        XCTAssertEqual(ServerManager.bundledBinaryPath(resourceURL: resources), binary)
        try await exerciseBackend(binary: binary, resourceURL: resources)
    }

    @MainActor
    private func exerciseBackend(binary: String, resourceURL: URL?) async throws {
        // Dedicated suite: the test never touches the user's real preferences.
        let suite = TestDefaultsSuite("com.symaira.eraseme.rust-backend-test")
        let defaults = suite.defaults
        let previousHost = MCPClient.configuredHost
        let previousPort = MCPClient.configuredPort
        let previousDataDir = MCPClient.configuredDataDir
        defer {
            suite.remove()
            MCPClient.configuredHost = previousHost
            MCPClient.configuredPort = previousPort
            MCPClient.configuredDataDir = previousDataDir
        }

        let dataDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("symeraseme-rust-app-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: dataDir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dataDir) }
        isolateIdentity(in: dataDir)

        let store = InMemoryAPIKeyStore()
        let manager = ServerManager(
            resourceURL: resourceURL, executableURL: nil, apiKeyStore: store, defaults: defaults
        )
        manager.binaryPath = resourceURL == nil ? binary : ""
        manager.dataDir = dataDir.path
        manager.host = "127.0.0.1"
        manager.port = try Self.freePort()
        manager.anthropicKey = ""
        manager.start()
        defer { manager.stop() }

        try await Self.waitUntil(timeout: 10) {
            guard manager.isRunning,
                  FileManager.default.fileExists(atPath: dataDir.appendingPathComponent("mcp_token").path) else {
                return false
            }
            return await MCPClient.shared.ping() == .connected
        }

        let token = try String(contentsOf: dataDir.appendingPathComponent("mcp_token"), encoding: .utf8)
            .trimmingCharacters(in: .whitespacesAndNewlines)
        XCTAssertFalse(token.isEmpty, "The server must write its per-run bearer token")

        var unauthenticated = URLRequest(url: URL(string: "http://127.0.0.1:\(manager.port)/")!)
        unauthenticated.httpMethod = "POST"
        unauthenticated.setValue("application/json", forHTTPHeaderField: "Content-Type")
        unauthenticated.httpBody = try JSONSerialization.data(withJSONObject: [
            "jsonrpc": "2.0", "method": "tools/list", "params": [:], "id": 1
        ])
        let (_, unauthenticatedResponse) = try await URLSession.shared.data(for: unauthenticated)
        XCTAssertEqual((unauthenticatedResponse as? HTTPURLResponse)?.statusCode, 401)

        let tools = try await MCPClient.shared.listTools()
        XCTAssertTrue(tools.contains { $0["name"] as? String == "list_brokers" })
        let call = try await MCPClient.shared.callToolRaw("list_brokers")
        XCTAssertEqual(call["total"] as? Int, 1273, "default total keeps the registry size")
        XCTAssertEqual(call["count"] as? Int, 50, "default answer is a bounded page")
        XCTAssertNotNil(call["next_cursor"] as? String)
        XCTAssertEqual(call["detail"] as? String, "summary")
        // #1342: the app walks full-detail pages to keep every broker visible.
        let allBrokers = try await BrokerCatalog.load()
        XCTAssertEqual(allBrokers.total, 1273)
        XCTAssertEqual(allBrokers.brokers.count, 1273)
        let brokerList: BrokerListResponse = try await MCPClient.shared.callTool(
            "list_brokers", arguments: ["detail": "full", "limit": 1])
        XCTAssertEqual(brokerList.count, brokerList.brokers.count)
        // The page models decode the live server's answers (#1310, #1311).
        let requests: RequestListResponse = try await MCPClient.shared.callTool("list_requests")
        XCTAssertEqual(requests.total, 0)
        XCTAssertTrue(requests.items.isEmpty)
        let calendar: CalendarData = try await MCPClient.shared.callTool("get_calendar", arguments: ["weeks": 8])
        XCTAssertEqual(calendar.horizonWeeks, 8)
        XCTAssertTrue(calendar.weeks.isEmpty)

        // A successful create clears the New Campaign form (#1316).
        let campaigns = CampaignsViewModel()
        campaigns.newCampaignId = "app-form-reset"
        campaigns.newCampaignJurisdiction = "DE"
        campaigns.newCampaignMaxBrokers = 2
        await campaigns.createCampaign()
        XCTAssertNotNil(campaigns.planResult, "the create must succeed against the live server")
        XCTAssertEqual(campaigns.newCampaignId, "")
        XCTAssertEqual(campaigns.newCampaignJurisdiction, "")
        XCTAssertEqual(campaigns.newCampaignMaxBrokers, 30)

        // Filters that match no broker create no campaign and report no success (#1318).
        let zeroMatch = CampaignsViewModel()
        zeroMatch.newCampaignId = "app-zero-match"
        zeroMatch.newCampaignJurisdiction = "DE"
        zeroMatch.newCampaignLaw = "CCPA"
        _ = await zeroMatch.createCampaign()
        XCTAssertNil(zeroMatch.planResult, "a zero-match create must not report success")
        let dashboard: DashboardData = try await MCPClient.shared.callTool("get_dashboard_data")
        XCTAssertFalse(dashboard.campaigns.contains { $0.id == "app-zero-match" })

        // Every jurisdiction the filter menus offer selects at least one broker (#1313).
        let facets = RegistryFacets(allBrokers.brokers)
        XCTAssertTrue(facets.categories.contains("other"))
        XCTAssertFalse(facets.jurisdictions.isEmpty)
        for jurisdiction in facets.jurisdictions {
            let matches: BrokerListResponse = try await MCPClient.shared.callTool(
                "list_brokers", arguments: ["jurisdiction": jurisdiction])
            XCTAssertGreaterThan(matches.total, 0, "jurisdiction \(jurisdiction) selects no broker")
        }

        guard let pid = manager.pid else {
            XCTFail("The app did not retain the launched backend PID")
            return
        }
        manager.stop()
        try await Self.waitUntil(timeout: 5) { !manager.isRunning && kill(pid, 0) == -1 && errno == ESRCH }
    }

    private static func waitUntil(
        timeout: TimeInterval,
        condition: @MainActor () async -> Bool
    ) async throws {
        let deadline = Date().addingTimeInterval(timeout)
        while Date() < deadline {
            if await condition() { return }
            try await Task.sleep(for: .milliseconds(50))
        }
        XCTFail("Condition was not met within \(timeout) seconds")
    }

    private static func freePort() throws -> Int {
        // ponytail: release the ephemeral listener before launch; retry if local port contention appears.
        let descriptor = socket(AF_INET, SOCK_STREAM, 0)
        guard descriptor >= 0 else { throw POSIXError(.init(rawValue: errno) ?? .EIO) }
        defer { close(descriptor) }

        var address = sockaddr_in()
        address.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
        address.sin_family = sa_family_t(AF_INET)
        address.sin_port = 0
        address.sin_addr = in_addr(s_addr: inet_addr("127.0.0.1"))
        let bound = withUnsafePointer(to: &address) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                Darwin.bind(descriptor, $0, socklen_t(MemoryLayout<sockaddr_in>.size))
            }
        }
        guard bound == 0 else { throw POSIXError(.init(rawValue: errno) ?? .EIO) }

        var assigned = sockaddr_in()
        var length = socklen_t(MemoryLayout<sockaddr_in>.size)
        let named = withUnsafeMutablePointer(to: &assigned) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                getsockname(descriptor, $0, &length)
            }
        }
        guard named == 0 else { throw POSIXError(.init(rawValue: errno) ?? .EIO) }
        return Int(UInt16(bigEndian: assigned.sin_port))
    }
}
