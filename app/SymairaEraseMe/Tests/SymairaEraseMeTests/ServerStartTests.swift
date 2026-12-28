import XCTest
@testable import SymairaEraseMe

/// The first seconds are a start, not an outage: the app says so until the
/// engine answers, and still reports a start that failed.
@MainActor
final class ServerStartTests: XCTestCase {
    private var suite: TestDefaultsSuite!
    private var previous = (host: "", port: 0)

    override func setUp() async throws {
        try await super.setUp()
        suite = TestDefaultsSuite("com.symaira.eraseme.start-test")
        previous = (MCPClient.configuredHost, MCPClient.configuredPort)
    }

    override func tearDown() async throws {
        suite.remove()
        MCPClient.configuredHost = previous.host
        MCPClient.configuredPort = previous.port
        try await super.tearDown()
    }

    private func makeManager(
        timeout: Duration = .seconds(30), probe: @escaping ServerManager.Probe
    ) -> ServerManager {
        ServerManager(
            resourceURL: nil, executableURL: nil, apiKeyStore: TestAPIKeyStore(), defaults: suite.defaults,
            startsAutomatically: true, startTimeout: timeout, probe: probe)
    }

    /// A process that runs but never answers.
    private func silentEngine() throws -> String {
        let script = FileManager.default.temporaryDirectory.appendingPathComponent("silent-\(UUID().uuidString).sh")
        try "#!/bin/sh\nexec sleep 60\n".write(to: script, atomically: true, encoding: .utf8)
        try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: script.path)
        addTeardownBlock { try? FileManager.default.removeItem(at: script) }
        return script.path
    }

    func testTheFirstAnswerEndsTheStartWithoutWaitingForThePoller() async throws {
        var answers = false
        let manager = makeManager { answers ? .connected : .unreachable }
        manager.binaryPath = try silentEngine()
        defer { manager.stopForTermination() }
        XCTAssertTrue(manager.isStarting, "nothing may look like an outage before the first answer")

        Task {
            try await Task.sleep(for: .milliseconds(500))
            answers = true
        }
        let began = ContinuousClock.now
        await manager.autoStartIfNeeded()

        XCTAssertTrue(manager.mcpReachable)
        XCTAssertFalse(manager.isStarting)
        XCTAssertNil(manager.lastError)
        XCTAssertLessThan(ContinuousClock.now - began, .seconds(8), "the shared poller asks only every ten seconds")
    }

    func testAStartThatCannotWorkEndsWithItsReason() async {
        let manager = makeManager { .unreachable }
        manager.host = "0"
        await manager.autoStartIfNeeded()
        XCTAssertFalse(manager.isStarting)
        XCTAssertNotNil(manager.lastError)
    }

    func testAnEngineThatNeverAnswersIsReportedAsUnreachable() async throws {
        let manager = makeManager(timeout: .milliseconds(300)) { .unreachable }
        manager.binaryPath = try silentEngine()
        defer { manager.stopForTermination() }
        await manager.autoStartIfNeeded()
        XCTAssertFalse(manager.isStarting)
        XCTAssertFalse(manager.mcpReachable)
    }
}
