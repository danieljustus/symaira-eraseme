import SwiftUI
import SymairaTheme

/// Manual tasks view — list and complete tasks requiring human intervention.
struct ManualTasksView: View {
    @StateObject private var vm = ManualTasksViewModel()
    @State private var selectedTask: ManualTask?
    @State private var completionNotes: String = ""

    var body: some View {
        // The page does not scroll: the table fills the remaining height, so
        // pending tasks are reachable with one scroll surface (LAYOUT-5, #1410).
        SymairaPage(
            title: "Manual Tasks", subtitle: "Tasks requiring human intervention",
            scrolls: false
        ) {
            SymairaSegmentedControl(
                "Filter", selection: $vm.filterStatus,
                options: [("", "All"), ("pending", "Pending"), ("completed", "Completed")])
            .frame(width: 360)
            Spacer()
            PageRefreshButton(title: "Manual Tasks", refresh: { await vm.refresh() })
        } content: {
            if let success = vm.successMessage {
                SymairaNotice(message: success, tone: .positive)
            }
            SymairaPageState(state: vm.state.pageState, loading: "Loading tasks…", retry: { Task { await vm.refresh() } }) { _ in
                // Counts only make sense for loaded data; failures start where every page's content starts.
                VStack(spacing: SymairaSpacing.medium) {
                    summaryCards
                    if vm.tasks.isEmpty {
                        SymairaPageEmpty(
                            icon: .checklist,
                            title: "No Manual Tasks",
                            message: "No matching tasks. Broker web forms and verification steps are handled here manually."
                        )
                    } else {
                        tasksTable
                    }
                }
            }
        }
        .task { await vm.refresh() }
        // Presenting by item hands the selected task to the sheet; a separate
        // boolean let the first presentation render before the task was set
        // (#1314).
        .sheet(item: $selectedTask) { task in
            completeSheet(task)
        }
    }

    private var summaryCards: some View {
        LazyVGrid(columns: [
            GridItem(.flexible()),
            GridItem(.flexible()),
        ], spacing: SymairaSpacing.medium) {
            DashboardTileView(title: "Pending", value: vm.pendingTasks, tone: .warning, icon: .pending)
            DashboardTileView(title: "Completed", value: vm.completedTasks, tone: .positive, icon: .success)
        }
    }

    private var tasksTable: some View {
        VStack(alignment: .leading, spacing: SymairaSpacing.small) {
            // Explicit widths keep the rows inside the card at the default
            // window size (#1410).
            Table(vm.tasks) {
                TableColumn("ID") { Text("\($0.taskId.plainDigits)") }
                    .width(min: 40, ideal: 48)
                TableColumn("Broker") { Text($0.brokerName) }
                    .width(min: 100, ideal: 150)
                TableColumn("Reason") { Text($0.reasonDisplay) }
                    .width(min: 96, ideal: 120)
                TableColumn("Status") {
                    StatusBadge(status: $0.status, compact: true)
                }
                .width(min: 100, ideal: 110)
                TableColumn("Created") {
                    if let date = $0.createdDate {
                        Text(date.formatted(.dateTime.month().day()))
                    }
                }
                .width(min: 60, ideal: 72)
                TableColumn("Actions") { task in
                    if task.status == "pending" {
                        Button("Complete") {
                            completionNotes = ""
                            selectedTask = task
                        }
                        .symairaButtonStyle(.secondary)
                    } else {
                        Text("Done")
                            .symairaText(.caption)
                    }
                }
                .width(min: 88, ideal: 96)
            }
            .frame(maxHeight: .infinity)
        }
        .symairaCard()
    }

    private func completeSheet(_ task: ManualTask) -> some View {
        NavigationStack {
            Form {
                Section("Task Details") {
                    LabeledContent("Broker") {
                        Text(task.brokerName).symairaText(.callout)
                    }
                    LabeledContent("Reason") {
                        Text(task.reasonDisplay).symairaText(.callout)
                    }
                    LabeledContent("Form") {
                        Link(task.formUrl, destination: URL(string: task.formUrl) ?? URL(string: "about:blank")!)
                            .symairaText(.caption)
                            .lineLimit(1)
                    }
                    if !task.instructions.isEmpty {
                        Text(task.instructions)
                            .symairaText(.secondary)
                    }
                }
                Section("Completion Notes") {
                    TextField("Completion Notes", text: $completionNotes, prompt: Text("Optional"), axis: .vertical)
                        .labelsHidden()
                        .lineLimit(3...6)
                        .accessibilityLabel("Completion Notes")
                }
            }
            .formStyle(.grouped)
            .symairaControlTier(.workbench)
            .navigationTitle("Complete Task")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { selectedTask = nil }
                        .symairaButtonStyle(.secondary)
                        .symairaToolbarItem()
                        .accessibilityIdentifier("symaira.sheet.dismiss")
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Mark Complete") {
                        Task {
                            await vm.completeTask(task, notes: completionNotes)
                            selectedTask = nil
                        }
                    }
                    .symairaButtonStyle(.primary)
                    .symairaToolbarItem()
                    .accessibilityIdentifier("symaira.sheet.primary")
                }
            }
        }
        .frame(width: 520, height: 500)
    }
}
