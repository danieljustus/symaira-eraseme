import Foundation
import SwiftUI

/// Production sources for campaign execution, named functions rather than
/// closures so tests can inject fakes without an actor-crossing default
/// argument.
@MainActor
enum CampaignExecutionSource {
    /// Issues the single-use consent token the confirmation alert implies.
    static func grantConsent() async throws -> String {
        let result = try await MCPClient.shared.callToolRaw(
            "grant", arguments: ["command": "execute"])
        guard let token = result["token"] as? String, !token.isEmpty else {
            throw MCPClientError.toolCallFailed(
                L("The server did not return a consent token."))
        }
        return token
    }

    static func execute(campaignId: String, consentToken: String) async throws -> ExecuteResponse {
        try await MCPClient.shared.callTool("execute", arguments: [
            "campaign_id": campaignId,
            "consent_token": consentToken,
        ])
    }
}

/// View model for the Campaigns view.
@MainActor
final class CampaignsViewModel: ObservableObject {
    typealias ConsentGranter = () async throws -> String
    typealias Executor = (_ campaignId: String, _ consentToken: String) async throws -> ExecuteResponse

    @Published var state: ViewState<[DashboardCampaign]> = .idle
    @Published var planResult: PlanCreateResponse?
    @Published var executeResult: ExecuteResponse?

    /// New campaign form fields.
    @Published var newCampaignId: String = ""
    @Published var newCampaignJurisdiction: String = ""
    @Published var newCampaignLaw: String = ""
    @Published var newCampaignPriority: String = ""
    @Published var newCampaignMaxBrokers: Int = 30

    private let grantConsent: ConsentGranter
    private let execute: Executor

    init(
        grantConsent: @escaping ConsentGranter = CampaignExecutionSource.grantConsent,
        execute: @escaping Executor = CampaignExecutionSource.execute
    ) {
        self.grantConsent = grantConsent
        self.execute = execute
    }

    /// Values the filter menus offer, taken from the registry itself (#1318).
    @Published var facets = RegistryFacets()
    /// Active brokers the current filters select, counted by the server's own
    /// filter; nil while unknown.
    @Published var matchCount: Int?

    var campaigns: [DashboardCampaign] { state.value ?? [] }
    var isLoading: Bool { state.isLoading }
    var errorMessage: String? { state.errorMessage }

    /// Whether the Create Campaign button may be used: the campaign id must
    /// be non-empty after trimming whitespace (issue #642).
    /// A filter combination that matches no broker cannot be created either:
    /// the server would still record an empty campaign (#1318).
    var canCreateCampaign: Bool {
        !newCampaignId.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && matchCount != 0
    }

    private var filterArguments: ToolArguments {
        var args: ToolArguments = [:]
        if !newCampaignJurisdiction.isEmpty { args["jurisdiction"] = newCampaignJurisdiction }
        if !newCampaignLaw.isEmpty { args["law"] = newCampaignLaw }
        if !newCampaignPriority.isEmpty { args["priority"] = newCampaignPriority }
        return args
    }

    /// Loads the menu values once, then counts the brokers the filters select.
    func refreshMatches() async {
        do {
            if facets == RegistryFacets() {
                let all = try await BrokerCatalog.load()
                facets = RegistryFacets(all.brokers)
            }
            // #1342: the total counts all matches, not just this page.
            let matches: BrokerListResponse = try await MCPClient.shared.callTool(
                "list_brokers", arguments: filterArguments)
            matchCount = matches.total
        } catch {
            matchCount = nil
        }
    }

    func refresh() async {
        state = .loading

        do {
            let dashboardData: DashboardData = try await MCPClient.shared.callTool("get_dashboard_data")
            state = .loaded(dashboardData.campaigns)
        } catch {
            state = .failed(error.localizedDescription)
        }
    }

    /// Returns false, without creating anything, when the filters match no
    /// broker; the form then stays open with its warning.
    @discardableResult
    func createCampaign() async -> Bool {
        await refreshMatches()
        guard matchCount != 0 else { return false }
        state = .loading

        var args = filterArguments
        args["campaign_id"] = newCampaignId
        if newCampaignMaxBrokers > 0 { args["max_brokers"] = newCampaignMaxBrokers }

        do {
            planResult = try await MCPClient.shared.callTool("plan_create", arguments: args)
            // The next New Campaign starts empty; a failed create keeps the
            // input for correction (#1316).
            clearFormFields()
            // Refresh the campaign list
            await refresh()
        } catch {
            state = .failed(error.localizedDescription)
        }
        return true
    }

    /// The Execute alert is the user's confirmation. The app exchanges it for
    /// a single-use consent token before the live run, so a run without consent
    /// still fails closed (#1400).
    func executeCampaign(_ campaignId: String) async {
        state = .loading
        executeResult = nil

        do {
            let consentToken = try await grantConsent()
            executeResult = try await execute(campaignId, consentToken)
        } catch {
            state = .failed(error.localizedDescription)
        }
    }

    func resetForm() {
        clearFormFields()
        planResult = nil
        executeResult = nil
    }

    private func clearFormFields() {
        newCampaignId = ""
        newCampaignJurisdiction = ""
        newCampaignLaw = ""
        newCampaignPriority = ""
        newCampaignMaxBrokers = 30
        matchCount = nil
    }
}
