import SymairaTheme
import XCTest
@testable import SymairaEraseMe

/// #1400: Execute must obtain consent inside the app, and a missing token must
/// keep the live run from starting. #1484: the page says what the run did.
@MainActor
final class CampaignExecutionTests: XCTestCase {
    private func response(_ results: String = "[]", planned: Int = 1, batch: Int = 1) throws -> ExecuteResponse {
        try JSONDecoder().decode(ExecuteResponse.self, from: Data("""
        {"campaign_id":"c1","total_planned":\(planned),"batch_size":\(batch),"results":\(results)}
        """.utf8))
    }

    /// Never the real loader: it would ask whatever listens on the default port.
    private func campaigns() throws -> [DashboardCampaign] {
        try JSONDecoder().decode([DashboardCampaign].self, from: Data("""
        [{"id":"c1","total":3,"planned":3,"sent":0,"awaiting_ack":0,"awaiting_response":0,
          "confirmed":0,"rejected":0,"overdue":0}]
        """.utf8))
    }

    func testExecuteExchangesTheConfirmationForASingleUseToken() async throws {
        var grants = 0
        var receivedToken: String?
        let answer = try response(#"[{"request_id":1,"success":true}]"#, planned: 9)
        let list = try campaigns()
        let vm = CampaignsViewModel(
            grantConsent: {
                grants += 1
                return "tok-1"
            },
            execute: { _, token in
                receivedToken = token
                return answer
            },
            loadCampaigns: { list })

        await vm.executeCampaign("c1")

        XCTAssertEqual(grants, 1)
        XCTAssertEqual(receivedToken, "tok-1")
        XCTAssertEqual(
            vm.executeResult?.message,
            String(format: L("Still planned: %d. Execute the campaign again to continue."), 3),
            "the rest must be the number of the list on the same page")
        XCTAssertNil(vm.errorMessage)
        XCTAssertEqual(vm.campaigns.map(\.id), ["c1"], "the list must come back after the run")
        XCTAssertFalse(vm.isExecuting)
    }

    func testExecuteDoesNotRunLiveWithoutAConsentToken() async throws {
        var executed = false
        let answer = try response()
        let vm = CampaignsViewModel(
            grantConsent: { throw MCPClientError.toolCallFailed("identity: consent denied") },
            execute: { _, _ in
                executed = true
                return answer
            },
            loadCampaigns: { [] })

        await vm.executeCampaign("c1")

        XCTAssertFalse(executed, "a live run must fail closed without consent")
        XCTAssertNil(vm.executeResult)
        XCTAssertNotNil(vm.errorMessage)
        XCTAssertFalse(vm.isExecuting)
    }

    // MARK: - What the run did

    func testFailedRequestsAreNoSuccess() throws {
        let failed = #"[{"request_id":1,"success":false,"error":"no host"},{"request_id":2,"success":false,"error":"no host"}]"#
        let outcome = ExecuteOutcome(try response(failed, planned: 2, batch: 2), stillPlanned: 2)
        XCTAssertEqual(outcome.tone, .critical)
        XCTAssertEqual(outcome.title, L("No request was sent"))
        XCTAssertEqual(outcome.message, String(format: L("%d failed: %@"), 2, "no host"))
    }

    func testAWebFormIsNeitherSentNorFailed() throws {
        let mixed = #"[{"request_id":1,"success":false,"status":"manual_action_required","task_id":7},{"request_id":2,"success":true,"to":"a@example.invalid"}]"#
        let outcome = ExecuteOutcome(try response(mixed, planned: 9, batch: 2), stillPlanned: 7)
        XCTAssertEqual(outcome.tone, .warning)
        XCTAssertEqual(outcome.title, String(format: L("%d request sent"), 1))
        XCTAssertEqual(outcome.message, [
            String(format: L("%d request needs a web form. Finish it in Manual Tasks."), 1),
            String(format: L("Still planned: %d. Execute the campaign again to continue."), 7),
        ].joined(separator: "\n"))
    }

    /// Without a mail account the web form leaves the plan and the mail does not.
    func testAFailedRequestCanStayPlanned() throws {
        let mixed = #"[{"request_id":1,"success":false,"status":"manual_action_required","task_id":7},{"request_id":2,"success":false,"error":"no host"}]"#
        let outcome = ExecuteOutcome(try response(mixed, planned: 9, batch: 2), stillPlanned: 8)
        XCTAssertEqual(outcome.tone, .critical)
        XCTAssertTrue(outcome.message.hasSuffix(
            String(format: L("Still planned: %d. Execute the campaign again to continue."), 8)), outcome.message)
    }

    func testAnUnknownRestIsNotClaimed() throws {
        let sent = #"[{"request_id":1,"success":true}]"#
        XCTAssertEqual(ExecuteOutcome(try response(sent, planned: 9), stillPlanned: nil).message, "")
    }

    func testACompleteRunIsASuccess() throws {
        let sent = #"[{"request_id":1,"success":true},{"request_id":2,"success":true}]"#
        let outcome = ExecuteOutcome(try response(sent, planned: 2, batch: 2), stillPlanned: 0)
        XCTAssertEqual(outcome.tone, .positive)
        XCTAssertEqual(outcome.title, String(format: L("%d requests sent"), 2))
        XCTAssertEqual(outcome.message, L("All planned requests of this campaign are sent."))
    }

    func testAnEmptyRunSaysThatNothingWasPlanned() throws {
        let outcome = ExecuteOutcome(try response(planned: 0, batch: 0), stillPlanned: 0)
        XCTAssertEqual(outcome.tone, .neutral)
        XCTAssertEqual(outcome.message, L("This campaign has no planned requests."))
    }
}
