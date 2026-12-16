import Foundation

/// Production sources for breach alerts, named functions so tests can inject
/// fakes without actor-crossing default arguments.
@MainActor
enum AlertSource {
    static func list() async throws -> AlertsListResponse {
        try await MCPClient.shared.callTool("monitor_alerts_list")
    }

    static func show(id: String) async throws -> BreachAlert {
        try await MCPClient.shared.callTool("monitor_alerts_show", arguments: ["id": id])
    }

    static func update(_ arguments: ToolArguments) async throws -> BreachAlert {
        try await MCPClient.shared.callTool("monitor_alerts_update", arguments: arguments)
    }
}

/// Explicit payload for `monitor_alerts_update`; every write carries
/// `confirm: true` because it follows an explicit local user action.
enum AlertUpdateRequest {
    static func payload(action: String, id: String, note: String?) -> ToolArguments {
        var arguments: ToolArguments = ["action": action, "id": id, "confirm": true]
        if let note, !note.isEmpty { arguments["note"] = note }
        return arguments
    }
}

/// View model for the Alerts page (#1456).
@MainActor
final class AlertsViewModel: ObservableObject {
    typealias ListLoader = () async throws -> AlertsListResponse
    typealias DetailLoader = (String) async throws -> BreachAlert
    typealias Updater = (ToolArguments) async throws -> BreachAlert

    static let unresolvedFilter = "unresolved"
    static let resolvedFilter = "resolved"
    static let riskSort = "risk"
    static let dateSort = "date"

    @Published var state: ViewState<AlertsListResponse> = .idle
    /// `unresolved` or `resolved`; counts always describe the whole store.
    @Published var stateFilter: String = AlertsViewModel.unresolvedFilter
    /// `risk` (highest first) or `date` (newest first).
    @Published var sort: String = AlertsViewModel.riskSort
    /// Detail returned by `monitor_alerts_show` for the open sheet.
    @Published private(set) var detail: BreachAlert?
    @Published private(set) var detailError: String?
    @Published private(set) var actionNotice: String?
    @Published private(set) var actionError: String?
    @Published private(set) var isUpdating = false

    private let loadList: ListLoader
    private let loadDetail: DetailLoader
    private let update: Updater

    init(
        loadList: @escaping ListLoader = AlertSource.list,
        loadDetail: @escaping DetailLoader = AlertSource.show,
        update: @escaping Updater = AlertSource.update
    ) {
        self.loadList = loadList
        self.loadDetail = loadDetail
        self.update = update
    }

    var isLoading: Bool { state.isLoading }
    var errorMessage: String? { state.errorMessage }
    var alerts: [BreachAlert] { state.value?.alerts ?? [] }
    var unresolvedCount: Int { state.value?.unresolved ?? 0 }
    var resolvedCount: Int { state.value?.resolved ?? 0 }
    var isEmpty: Bool { state.value?.alerts.isEmpty ?? true }

    /// Empty-state copy for the whole list and for an empty tab (#1456).
    var emptyTitle: String {
        if isEmpty { return L("No Breach Alerts") }
        return stateFilter == Self.resolvedFilter ? L("No Resolved Alerts") : L("No Unresolved Alerts")
    }

    var emptyMessage: String {
        if isEmpty {
            return L("Enable breach monitoring in Settings to check your addresses for known data breaches.")
        }
        return stateFilter == Self.resolvedFilter
            ? L("Resolved alerts appear here after they are resolved.")
            : L("All alerts are resolved. Switch to Resolved to review them.")
    }

    /// Visible rows: filtered by the state switch, then ordered by the sort picker.
    var displayedAlerts: [BreachAlert] {
        let filtered = alerts.filter { $0.normalizedState == stateFilter }
        return filtered.sorted { lhs, rhs in
            if sort == Self.dateSort {
                if lhs.discoveredAt != rhs.discoveredAt { return lhs.discoveredAt > rhs.discoveredAt }
                return lhs.id < rhs.id
            }
            let lhsRank = Self.riskRank(lhs.risk)
            let rhsRank = Self.riskRank(rhs.risk)
            if lhsRank != rhsRank { return lhsRank > rhsRank }
            if lhs.discoveredAt != rhs.discoveredAt { return lhs.discoveredAt > rhs.discoveredAt }
            return lhs.id < rhs.id
        }
    }

    static func riskRank(_ risk: String) -> Int {
        switch risk.lowercased() {
        case "high": return 3
        case "medium": return 2
        case "low": return 1
        default: return 0
        }
    }

    func refresh() async {
        state = .loading
        actionError = nil
        do {
            let response = try await loadList()
            state = .loaded(response)
        } catch {
            state = .failed(error.localizedDescription)
        }
    }

    /// Opens the native detail sheet: the list row is shown immediately and
    /// refreshed from `monitor_alerts_show`.
    func openDetail(id: String) async {
        detailError = nil
        if let row = alerts.first(where: { $0.id == id }) {
            detail = row
        }
        do {
            let fresh = try await loadDetail(id)
            detail = fresh
            apply(fresh)
        } catch {
            detailError = error.localizedDescription
        }
    }

    func dismissDetail() {
        detail = nil
        detailError = nil
    }

    func resolve(_ alert: BreachAlert, note: String? = nil) async {
        await perform(action: "resolve", on: alert, note: note, success: L("Alert resolved."))
    }

    func reopen(_ alert: BreachAlert, note: String? = nil) async {
        await perform(action: "reopen", on: alert, note: note, success: L("Alert reopened."))
    }

    func createTasks(_ alert: BreachAlert, note: String? = nil) async {
        await perform(action: "create_tasks", on: alert, note: note, success: L("Remediation tasks created."))
    }

    private func perform(action: String, on alert: BreachAlert, note: String?, success: String) async {
        actionNotice = nil
        actionError = nil
        isUpdating = true
        defer { isUpdating = false }
        do {
            let updated = try await update(AlertUpdateRequest.payload(action: action, id: alert.id, note: note))
            apply(updated)
            actionNotice = success
        } catch {
            actionError = error.localizedDescription
        }
    }

    /// Replaces one alert and moves the counts according to its state change,
    /// so resolving or reopening updates the list and switch counts without a
    /// manual refresh (#1456).
    private func apply(_ updated: BreachAlert) {
        guard let response = state.value else { return }
        let previous = response.alerts.first { $0.id == updated.id }
        var unresolved = response.unresolved
        var resolved = response.resolved
        if let previous, previous.normalizedState != updated.normalizedState {
            if previous.isUnresolved { unresolved -= 1 } else { resolved -= 1 }
            if updated.isUnresolved { unresolved += 1 } else { resolved += 1 }
        }
        let alerts = response.alerts.map { $0.id == updated.id ? updated : $0 }
        state = .loaded(AlertsListResponse(
            alerts: alerts, unresolved: max(0, unresolved), resolved: max(0, resolved)))
        if detail?.id == updated.id { detail = updated }
    }
}
