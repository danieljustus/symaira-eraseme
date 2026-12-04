import Foundation

/// Production sources for the manual-task view model, named functions rather
/// than closures so a test can inject fakes without an actor-crossing default
/// argument (see `BrokerCatalog.serverPage`).
@MainActor
enum ManualTaskSource {
    static func load() async throws -> ManualTaskListResponse {
        try await MCPClient.shared.callTool("manual_tasks_list")
    }

    static func complete(taskId: Int, notes: String) async throws -> String? {
        let result = try await MCPClient.shared.callToolRaw(
            "manual_tasks_complete", arguments: ["task_id": taskId, "notes": notes])
        return result["message"] as? String
    }
}

/// View model for the Manual Tasks view.
@MainActor
final class ManualTasksViewModel: ObservableObject {
    typealias TaskLoader = () async throws -> ManualTaskListResponse
    typealias Completer = (Int, String) async throws -> String?

    @Published var state: ViewState<[ManualTask]> = .idle
    @Published var successMessage: String?

    /// Filter by status.
    @Published var filterStatus: String = ""

    /// Every task from the last unfiltered load. The filter only narrows the
    /// visible rows, never the counts (#1409).
    @Published private var allTasks: [ManualTask] = []

    private let loadTasks: TaskLoader
    private let complete: Completer

    init(loadTasks: @escaping TaskLoader = ManualTaskSource.load,
         complete: @escaping Completer = ManualTaskSource.complete) {
        self.loadTasks = loadTasks
        self.complete = complete
    }

    /// Pending tasks first, then newest (#1410), narrowed by the filter.
    var tasks: [ManualTask] {
        sortedTasks.filter { filterStatus.isEmpty || $0.status == filterStatus }
    }
    var isLoading: Bool { state.isLoading }
    var errorMessage: String? { state.errorMessage }
    var pendingTasks: Int { allTasks.filter { $0.status == "pending" }.count }
    var completedTasks: Int { allTasks.filter { $0.status == "completed" }.count }

    private var sortedTasks: [ManualTask] {
        allTasks.sorted { lhs, rhs in
            let lhsPending = lhs.status == "pending"
            let rhsPending = rhs.status == "pending"
            if lhsPending != rhsPending { return lhsPending }
            return (lhs.createdDate ?? .distantPast) > (rhs.createdDate ?? .distantPast)
        }
    }

    /// `clearingNotice` stays false for the refresh that follows a completion,
    /// so the positive notice survives it (#1409).
    func refresh(clearingNotice: Bool = true) async {
        state = .loading
        if clearingNotice { successMessage = nil }

        do {
            let response = try await loadTasks()
            allTasks = response.tasks
            state = .loaded(response.tasks)
        } catch {
            state = .failed(error.localizedDescription)
        }
    }

    func completeTask(_ task: ManualTask, notes: String = "") async {
        state = .loading

        do {
            if let message = try await complete(task.taskId, notes) {
                successMessage = message
            }
            await refresh(clearingNotice: false)
        } catch {
            state = .failed(error.localizedDescription)
        }
    }
}
