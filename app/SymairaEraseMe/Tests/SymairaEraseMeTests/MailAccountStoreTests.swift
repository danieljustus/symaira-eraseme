import SymairaCLIRunner
import XCTest
@testable import SymairaEraseMe

/// The mail account in the app: read and written by the command, the password
/// only on its standard input. No test touches a keychain or a mail server.
@MainActor
final class MailAccountStoreTests: XCTestCase {
    private func result(_ code: Int32, stdout: String = "", stderr: String = "") -> CLIResult {
        CLIResult(stdout: Data(stdout.utf8), stderr: Data(stderr.utf8), exitCode: code)
    }

    private let none = #"{"source":"none","host":null,"port":null,"encryption":null,"username":null,"from":null,"password":null}"#
    private let stored = #"{"source":"account","host":"smtp.example.invalid","port":465,"encryption":"tls","username":"jane@example.invalid","from":"jane@example.invalid","password":"keychain"}"#

    func testNoAccountBlocksExecutionOnlyForTheOwnServer() async {
        let store = MailAccountStore { _, _, _ in self.result(0, stdout: self.none) }
        XCTAssertFalse(MailAccountStore.blocksExecution(serverPID: 1, state: store.state), "unknown is not missing")
        await store.load()
        XCTAssertEqual(store.state, .missing)
        XCTAssertNil(store.account)
        XCTAssertTrue(MailAccountStore.blocksExecution(serverPID: 1, state: store.state))
        XCTAssertFalse(MailAccountStore.blocksExecution(serverPID: nil, state: store.state))
    }

    func testAStoredAccountAndTheEnvironmentAreRead() async {
        let store = MailAccountStore { _, _, _ in self.result(0, stdout: self.stored) }
        await store.load()
        XCTAssertEqual(store.account?.port, 465)
        XCTAssertEqual(store.account?.comesFromEnvironment, false)
        XCTAssertFalse(MailAccountStore.blocksExecution(serverPID: 1, state: store.state))

        let variables = MailAccountStore { _, _, _ in
            self.result(0, stdout: self.stored.replacingOccurrences(of: #""source":"account""#, with: #""source":"environment""#))
        }
        await variables.load()
        XCTAssertEqual(variables.account?.comesFromEnvironment, true)
    }

    func testAnUnreadableAccountNamesItsReason() async {
        let store = MailAccountStore { _, _, _ in self.result(1, stderr: "mail account /x: is not valid TOML\n") }
        await store.load()
        XCTAssertEqual(store.state, .unreadable("mail account /x: is not valid TOML"))
        XCTAssertFalse(MailAccountStore.blocksExecution(serverPID: 1, state: store.state))
    }

    func testThePasswordGoesToStandardInputOnly() async {
        var calls: [(arguments: [String], stdin: Data?)] = []
        let store = MailAccountStore { arguments, stdin, _ in
            calls.append((arguments, stdin))
            return self.result(0, stdout: self.stored)
        }
        let secret = "dummy-mail-password"
        let error = await store.save(
            host: "smtp.example.invalid", port: "465", username: "jane@example.invalid", from: "", password: secret)
        XCTAssertNil(error)
        XCTAssertEqual(calls.first?.arguments, [
            "mail-account", "set", "--host=smtp.example.invalid", "--port=465",
            "--username=jane@example.invalid", "--password-stdin",
        ])
        XCTAssertTrue(calls.first?.stdin == Data((secret + "\n").utf8), "one line on standard input")
        XCTAssertFalse(calls.flatMap(\.arguments).contains { $0.contains(secret) })
        XCTAssertFalse(String(describing: store.state).contains(secret))

        calls = []
        _ = await store.save(
            host: "smtp.example.invalid", port: "465", username: "jane@example.invalid",
            from: "sender@example.invalid", password: "")
        XCTAssertEqual(calls.first?.arguments.contains("--password-stdin"), false, "keeps the stored one")
        XCTAssertEqual(calls.first?.arguments.contains("--from=sender@example.invalid"), true)
        XCTAssertNil(calls.first?.stdin)
    }

    func testARefusedSaveIsExplainedAndKeepsTheState() async {
        for (stderr, shown) in [
            ("a password is required for a new account or a changed server or user name: use --password-stdin",
             L("Enter the password. The stored one is kept only for the same server and user name.")),
            ("--from must be an email address (required when the user name is not one)",
             L("Enter a valid sender address. It is required when the user name is not an email address.")),
            ("cannot read the keychain; nothing was changed", "cannot read the keychain; nothing was changed"),
        ] {
            let store = MailAccountStore { _, _, _ in self.result(1, stderr: stderr + "\n") }
            let error = await store.save(host: "h", port: "587", username: "u", from: "", password: "")
            XCTAssertEqual(error, shown)
            XCTAssertEqual(store.state, .unknown)
        }
    }

    func testTheTestMailResultIsShownForSuccessAndFailure() async {
        let sent = MailAccountStore { _, _, timeout in
            XCTAssertEqual(timeout, MailAccountStore.testTimeout, "longer than the server may take")
            return self.result(0, stdout: #"{"sent":true,"to":"jane@example.invalid","reason":null,"detail":"ok"}"#)
        }
        let success = await sent.sendTest()
        XCTAssertEqual(success, .init(
            sent: true, message: String(format: L("Test mail sent to %@. Check the inbox."), "jane@example.invalid")))

        for reason in ["auth", "unreachable", "tls", "sender", "timeout", "other"] {
            let failed = MailAccountStore { _, _, _ in
                self.result(1, stdout: #"{"sent":false,"to":"j@x.invalid","reason":"\#(reason)","detail":"Server answer"}"#)
            }
            let outcome = await failed.sendTest()
            XCTAssertEqual(outcome, .init(
                sent: false, message: MailAccountStore.message(forReason: reason), detail: "Server answer"))
        }
        XCTAssertEqual(
            Set(["auth", "unreachable", "tls", "sender", "timeout", "other"].map(MailAccountStore.message(forReason:))).count,
            6, "each reason has its own words")

        let broken = MailAccountStore { _, _, _ in self.result(1, stderr: "email: cannot resolve SMTP password\n") }
        let outcome = await broken.sendTest()
        XCTAssertEqual(outcome.detail, "email: cannot resolve SMTP password")
        XCTAssertFalse(outcome.sent)
    }

    func testEveryProviderIsFoundAgainByItsServerAndPort() {
        for provider in MailProvider.all {
            XCTAssertEqual(MailProvider.matching(host: provider.host, port: String(provider.port)), provider)
            XCTAssertTrue([465, 587].contains(provider.port), provider.id)
        }
        XCTAssertNil(MailProvider.matching(host: "smtp.gmail.com", port: "25"))
    }

    /// `runCommand` hands its input to the process and to nothing else.
    func testRunCommandWritesStandardInput() async throws {
        let directory = FileManager.default.temporaryDirectory
            .appendingPathComponent("symeraseme-stdin-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        let suite = TestDefaultsSuite("com.symaira.eraseme.stdin-test")
        defer {
            suite.remove()
            try? FileManager.default.removeItem(at: directory)
        }
        let script = directory.appendingPathComponent("symeraseme")
        try Data("#!/bin/sh\necho \"$@\"\ncat\n".utf8).write(to: script)
        try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: script.path)
        let manager = ServerManager(
            resourceURL: nil, executableURL: nil, apiKeyStore: TestAPIKeyStore(), defaults: suite.defaults,
            probe: { .unreachable })
        manager.binaryPath = script.path

        let output = try await manager.runCommand(["mail-account", "set"], stdin: Data("dummy-input\n".utf8))

        XCTAssertEqual(output.stdoutText, "mail-account set\ndummy-input")
    }
}
