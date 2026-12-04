import Foundation

/// View model for the Requests view.
@MainActor
final class RequestsViewModel: ObservableObject {
    @Published var state: ViewState<[RemovalRequest]> = .idle
    @Published var total: Int = 0
    @Published var page: Int = 1
    @Published var pageSize: Int = 50

    /// Filters
    @Published var filterCampaignId: String = ""
    @Published var filterStatus: String = ""
    @Published var filterBrokerId: String = ""

    /// Selected request for detail view.
    @Published var selectedRequest: RemovalRequest?
    @Published var requestEvents: [RequestEvent] = []
    @Published var eventsState: ViewState<[RequestEvent]> = .idle

    /// Dashboard attention tiles can preselect a status filter (#1340).
    init(initialStatusFilter: String = "") {
        self.filterStatus = initialStatusFilter
    }

    var requests: [RemovalRequest] { state.value ?? [] }
    var isLoading: Bool { state.isLoading }
    var errorMessage: String? { state.errorMessage }

    var totalPages: Int { max(1, Int(ceil(Double(total) / Double(pageSize)))) }
    var hasPrevious: Bool { page > 1 }
    var hasNext: Bool { page < totalPages }

    /// Whether any filter narrows the list, so the empty state can say that no
    /// request matches the filters instead of suggesting a new campaign (#1403).
    var hasActiveFilters: Bool {
        !filterCampaignId.isEmpty || !filterStatus.isEmpty || !filterBrokerId.isEmpty
    }

    func clearFilters() {
        filterCampaignId = ""
        filterStatus = ""
        filterBrokerId = ""
    }

    func refresh() async {
        state = .loading

        var args: ToolArguments = [
            "page": page,
            "page_size": pageSize
        ]
        if !filterCampaignId.isEmpty { args["campaign_id"] = filterCampaignId }
        if !filterStatus.isEmpty { args["status"] = filterStatus }
        if !filterBrokerId.isEmpty { args["broker_id"] = filterBrokerId }

        do {
            let response: RequestListResponse = try await MCPClient.shared.callTool("list_requests", arguments: args)
            state = .loaded(response.items)
            total = response.total
        } catch {
            state = .failed(error.localizedDescription)
        }
    }

    func nextPage() {
        guard hasNext else { return }
        page += 1
        Task { await refresh() }
    }

    func previousPage() {
        guard hasPrevious else { return }
        page -= 1
        Task { await refresh() }
    }

    func loadEvents(for request: RemovalRequest) async {
        selectedRequest = request
        eventsState = .loading
        requestEvents = []

        do {
            // `get_events` answers a bare PascalCase array; the wrapper form is
            // still accepted (#1399).
            let data = try await MCPClient.shared.callToolJSONText(
                "get_events", arguments: ["request_id": request.id])
            let events = try RequestEvent.decodeList(from: data)
            requestEvents = events
            eventsState = .loaded(events)
        } catch {
            eventsState = .failed(error.localizedDescription)
        }
    }
}
