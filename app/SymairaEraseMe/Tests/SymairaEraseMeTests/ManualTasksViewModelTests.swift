import XCTest
@testable import SymairaEraseMe

/// #1409: the Pending/Completed counts describe the whole store, not the
/// filtered list, and the success notice survives the refresh that follows
/// marking a task complete.
@MainActor
final class ManualTasksViewModelTests: XCTestCase {
    private func task(id: Int, status: String, created: String) -> ManualTask {
        ManualTask(
            taskId: id, requestId: nil, brokerId: "broker-\(id)", brokerName: "Broker \(id)",
            formUrl: "https://example.com/form", reason: "generic_error", instructions: "",
            screenshotPath: nil, htmlSnapshotPath: nil, formFieldsJson: nil, status: status,
            createdAt: created, completedAt: nil, notes: nil)
    }

    private func viewModel(
        _ tasks: [ManualTask],
        completed: String? = "Task completed"
    ) -> ManualTasksViewModel {
        ManualTasksViewModel(
            loadTasks: { ManualTaskListResponse(tasks: tasks) },
            complete: { _, _ in completed })
    }

    func testCountsIgnoreTheStatusFilter() async {
        let vm = viewModel([
            task(id: 1, status: "pending", created: "2026-12-01T10:00:00Z"),
            task(id: 2, status: "pending", created: "2026-12-02T10:00:00Z"),
            task(id: 3, status: "completed", created: "2026-11-30T10:00:00Z"),
        ])
        await vm.refresh()
        XCTAssertEqual(vm.pendingTasks, 2)
        XCTAssertEqual(vm.completedTasks, 1)

        vm.filterStatus = "pending"
        XCTAssertEqual(vm.tasks.count, 2)
        XCTAssertEqual(vm.pendingTasks, 2)
        XCTAssertEqual(vm.completedTasks, 1)

        vm.filterStatus = "completed"
        XCTAssertEqual(vm.tasks.count, 1)
        XCTAssertEqual(vm.pendingTasks, 2)
        XCTAssertEqual(vm.completedTasks, 1)
    }

    func testPendingTasksSortBeforeCompletedAndNewestFirst() async {
        let vm = viewModel([
            task(id: 1, status: "completed", created: "2026-12-03T10:00:00Z"),
            task(id: 2, status: "pending", created: "2026-12-01T10:00:00Z"),
            task(id: 3, status: "pending", created: "2026-12-02T10:00:00Z"),
        ])
        await vm.refresh()
        XCTAssertEqual(vm.tasks.map(\.taskId), [3, 2, 1])
    }

    func testCompletionNoticeSurvivesItsRefresh() async {
        let tasks = [task(id: 1, status: "pending", created: "2026-12-01T10:00:00Z")]
        let vm = viewModel(tasks)
        await vm.refresh()
        XCTAssertNil(vm.successMessage)

        await vm.completeTask(tasks[0])
        XCTAssertEqual(vm.successMessage, "Task completed")

        // A user-initiated refresh starts a new notice cycle.
        await vm.refresh()
        XCTAssertNil(vm.successMessage)
    }

    /// The sheet shows the plain-language reason instead of the raw code.
    func testReasonReadsAsWords() {
        let model = task(id: 1, status: "pending", created: "2026-12-01T10:00:00Z")
        XCTAssertEqual(model.reasonDisplay, "Generic Error")
    }
}
