import SymairaCLIRunner
import XCTest
@testable import SymairaEraseMe

/// The identity profile in the app: read and written by the command, never
/// replaced when it cannot be read.
@MainActor
final class IdentityStoreTests: XCTestCase {
    private func result(_ code: Int32, stdout: String = "", stderr: String = "") -> CLIResult {
        CLIResult(stdout: Data(stdout.utf8), stderr: Data(stderr.utf8), exitCode: code)
    }

    func testAMissingProfileIsNoError() async {
        let store = IdentityStore { _ in self.result(1, stderr: "identity: profile not found\n") }
        await store.load()
        XCTAssertEqual(store.state, .missing)
        XCTAssertFalse(store.hasDetails)
    }

    func testAnUnreadableProfileNamesItsReason() async {
        let store = IdentityStore { _ in self.result(1, stderr: "identity: profile corrupt: header\n") }
        await store.load()
        XCTAssertEqual(store.state, .unreadable("identity: profile corrupt: header"))
    }

    func testAnUnreadableProfileComesWithAdvice() {
        let shown = { (message: String) in
            MCPClientError.jsonRPCError(JSONRPCError(code: -32603, message: message)).localizedDescription
        }
        XCTAssertEqual(
            shown("identity: profile corrupt: header"), L("Your saved details cannot be read. Settings shows why."))
        // Settings cannot explain these, so the page itself has to.
        for other in ["identity: profile not found", "identity: consent storage error", "campaign: unknown"] {
            XCTAssertTrue(shown(other).contains(other), other)
        }
        // Another key or an old format needs another way out than a refused keychain prompt.
        let wrongKey = IdentityStore.advice(for: "identity: profile corrupt: header")
        let refused = IdentityStore.advice(for: "identity: keychain access was not granted")
        XCTAssertNotNil(wrongKey)
        XCTAssertNotNil(refused)
        XCTAssertNotEqual(wrongKey, refused)
        XCTAssertEqual(IdentityStore.advice(for: "identity: legacy v0 profile (no AAD) is no longer supported"), wrongKey)
        XCTAssertNil(IdentityStore.advice(for: "The file does not exist."), "no advice for an unknown cause")
    }

    func testSavingWritesBothDetailsAndReadsThemBack() async {
        var calls: [[String]] = []
        let store = IdentityStore { arguments in
            calls.append(arguments)
            return self.result(
                0, stdout: #"{"full_name":"Jane Doe","addresses":[],"email_addresses":["jane@example.invalid","b@example.invalid"]}"#)
        }
        let error = await store.save(fullName: "Jane Doe", email: "jane@example.invalid")
        XCTAssertNil(error)
        XCTAssertEqual(calls, [
            ["init-profile", "--full-name=Jane Doe", "--email=jane@example.invalid"],
            ["show-profile", "--output", "json"],
        ])
        guard case .ready(let details) = store.state else { return XCTFail("\(store.state)") }
        XCTAssertEqual(details.fullName, "Jane Doe")
        XCTAssertEqual(details.email, "jane@example.invalid")
    }

    func testARefusedSaveReturnsTheReasonAndKeepsTheState() async {
        let store = IdentityStore { _ in self.result(1, stderr: "identity: mkdir failed\n") }
        let error = await store.save(fullName: "Jane Doe", email: "jane@example.invalid")
        XCTAssertEqual(error, "identity: mkdir failed")
        XCTAssertEqual(store.state, .unknown)
    }
}
