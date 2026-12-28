import Foundation
import SwiftUI
import SymairaTheme

/// Production sources for campaign execution, named functions rather than
/// closures so tests can inject fakes without an actor-crossing default
/// argument.
@MainActor
enum CampaignExecutionSource {
    /// Requests per run, the server's own default. Mail providers limit how
    /// much one account may send, so a run stays small and says what is left.
    static let batchSize = 5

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
            "batch_size": batchSize,
        ])
    }

    static func campaigns() async throws -> [DashboardCampaign] {
        let data: DashboardData = try await MCPClient.shared.callTool("get_dashboard_data")
        return data.campaigns
    }
}

/// What one run did, in the words of the page. The server answers a run whose
/// requests all failed like a complete one, so the results decide (#1484).
struct ExecuteOutcome {
    let title: String
    let message: String
    let tone: SymairaTone

    /// `stillPlanned` comes from the list after the run, nil when it could not
    /// be loaded. The answer cannot tell: some failed requests stay planned.
    init(_ response: ExecuteResponse, stillPlanned: Int?) {
        let results = response.results ?? []
        let sent = results.filter(\.success).count
        let manual = results.filter(\.needsManualTask).count
        let failures = results.filter { !$0.success && !$0.needsManualTask }

        title = sent == 0
            ? L("No request was sent")
            : String(format: sent == 1 ? L("%d request sent") : L("%d requests sent"), sent)
        var lines: [String] = []
        if results.isEmpty { lines.append(L("This campaign has no planned requests.")) }
        if manual > 0 {
            lines.append(String(
                format: manual == 1
                    ? L("%d request needs a web form. Finish it in Manual Tasks.")
                    : L("%d requests need a web form. Finish them in Manual Tasks."), manual))
        }
        // One line per reason: without mail settings all of them fail alike.
        for (reason, group) in Dictionary(grouping: failures, by: { $0.error ?? "" }).sorted(by: { $0.key < $1.key }) {
            lines.append(String(format: L("%d failed: %@"), group.count, reason))
        }
        if let stillPlanned, stillPlanned > 0, failures.count < results.count {
            lines.append(String(format: L("Still planned: %d. Execute the campaign again to continue."), stillPlanned))
        } else if stillPlanned == 0, sent > 0, sent == results.count {
            lines.append(L("All planned requests of this campaign are sent."))
        }
        message = lines.joined(separator: "\n")
        tone = !failures.isEmpty ? .critical : manual > 0 ? .warning : sent > 0 ? .positive : .neutral
    }
}

/// View model for the Campaigns view.
@MainActor
final class CampaignsViewModel: ObservableObject {
    typealias ConsentGranter = () async throws -> String
    typealias Executor = (_ campaignId: String, _ consentToken: String) async throws -> ExecuteResponse
    typealias Loader = () async throws -> [DashboardCampaign]

    @Published var state: ViewState<[DashboardCampaign]> = .idle
    @Published var planResult: PlanCreateResponse?
    @Published var executeResult: ExecuteOutcome?
    @Published private(set) var isExecuting = false

    /// New campaign form fields.
    @Published var newCampaignId: String = ""
    @Published var newCampaignJurisdiction: String = ""
    @Published var newCampaignLaw: String = ""
    @Published var newCampaignPriority: String = ""
    @Published var newCampaignMaxBrokers: Int = 30

    private let grantConsent: ConsentGranter
    private let execute: Executor
    private let loadCampaigns: Loader

    init(
        grantConsent: @escaping ConsentGranter = CampaignExecutionSource.grantConsent,
        execute: @escaping Executor = CampaignExecutionSource.execute,
        loadCampaigns: @escaping Loader = CampaignExecutionSource.campaigns
    ) {
        self.grantConsent = grantConsent
        self.execute = execute
        self.loadCampaigns = loadCampaigns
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
            state = .loaded(try await loadCampaigns())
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
        planResult = nil
        isExecuting = true
        defer { isExecuting = false }

        do {
            let consentToken = try await grantConsent()
            let answer = try await execute(campaignId, consentToken)
            isExecuting = false
            await refresh()
            executeResult = ExecuteOutcome(
                answer, stillPlanned: campaigns.first { $0.id == campaignId }?.planned)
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
