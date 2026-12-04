import XCTest
@testable import SymairaEraseMe

/// #1400: Execute must obtain consent inside the app, and a missing token must
/// keep the live run from starting.
@MainActor
final class CampaignExecutionTests: XCTestCase {
    private func response(campaign: String) -> ExecuteResponse {
        ExecuteResponse(
            message: "ok", campaignId: campaign, totalPlanned: 1, batchSize: 1, results: nil)
    }

    func testExecuteExchangesTheConfirmationForASingleUseToken() async {
        var grants = 0
        var receivedToken: String?
        let vm = CampaignsViewModel(
            grantConsent: {
                grants += 1
                return "tok-1"
            },
            execute: { campaignId, token in
                receivedToken = token
                return self.response(campaign: campaignId)
            })

        await vm.executeCampaign("c1")

        XCTAssertEqual(grants, 1)
        XCTAssertEqual(receivedToken, "tok-1")
        XCTAssertEqual(vm.executeResult?.message, "ok")
        XCTAssertNil(vm.errorMessage)
    }

    func testExecuteDoesNotRunLiveWithoutAConsentToken() async {
        var executed = false
        let vm = CampaignsViewModel(
            grantConsent: { throw MCPClientError.toolCallFailed("identity: consent denied") },
            execute: { campaignId, _ in
                executed = true
                return self.response(campaign: campaignId)
            })

        await vm.executeCampaign("c1")

        XCTAssertFalse(executed, "a live run must fail closed without consent")
        XCTAssertNil(vm.executeResult)
        XCTAssertNotNil(vm.errorMessage)
    }
}
