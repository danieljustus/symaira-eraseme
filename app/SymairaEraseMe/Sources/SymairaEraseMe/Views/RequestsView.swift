import SwiftUI
import SymairaTheme

/// Requests view — paginated list with filters and event detail.
struct RequestsView: View {
    @StateObject private var vm: RequestsViewModel
    @ObservedObject private var commands = AppCommandCenter.shared
    @State private var selection: RemovalRequest.ID?
    private let onFilterApplied: () -> Void

    init(initialStatusFilter: String? = nil, onFilterApplied: @escaping () -> Void = {}) {
        _vm = StateObject(wrappedValue: RequestsViewModel(initialStatusFilter: initialStatusFilter ?? ""))
        self.onFilterApplied = onFilterApplied
    }

    /// Backend status values (`list_requests` matches them exactly).
    private static let statusFilters = [
        "PLANNED", "AWAITING_ACK", "AWAITING_RESPONSE", "AWAITING_USER_ACTION", "CONFIRMED",
        "REJECTED_FINAL", "OVERDUE", "SEND_FAILED", "ESCALATED",
    ]

    var body: some View {
        // Not HSplitView: its NSSplitView ignores the toolbar safe area and clips the header.
        HStack(spacing: 0) {
            SymairaPage(
                title: L("Requests"), subtitle: String(format: L("%d total requests"), vm.total),
                scrolls: false, maxWidth: PageLayout.maxWidth
            ) {
                filters
                PageRefreshButton(title: L("Requests"), refresh: vm.refresh)
            } content: {
                SymairaPageState(state: vm.state.pageState, loading: L("Loading requests…"), retry: { Task { await vm.refresh() } }) { requests in
                    if requests.isEmpty {
                        if vm.hasActiveFilters {
                            // A filter without matches must not look like an
                            // empty database (#1403).
                            SymairaPageEmpty(
                                icon: .search,
                                title: L("No Matching Requests"),
                                message: L("No request matches these filters.")
                            ) {
                                Button(L("Clear Filters")) { vm.clearFilters() }
                                    .symairaButtonStyle(.secondary)
                            }
                        } else {
                            SymairaPageEmpty(
                                icon: .mail,
                                title: L("No Requests"),
                                message: L("Create a campaign to generate removal requests.")
                            )
                        }
                    } else {
                        requestsTable
                        pagination
                    }
                }
            }

            if selection != nil, let request = vm.selectedRequest {
                Divider().overlay(SymairaTokens.line)
                detailPanel(request: request)
                    .frame(width: 360)
            }
        }
        // Filters apply on change; the delay keeps typing from firing a request per key.
        .task(id: "\(vm.filterCampaignId)|\(vm.filterStatus)|\(vm.filterBrokerId)") {
            try? await Task.sleep(for: .milliseconds(300))
            guard !Task.isCancelled else { return }
            vm.page = 1
            await vm.refresh()
        }
        .onChange(of: selection) { _, id in
            guard let request = vm.requests.first(where: { $0.id == id }) else { return }
            Task { await vm.loadEvents(for: request) }
        }
        .onAppear { onFilterApplied() }
        .onChange(of: commands.refreshToken) { _, _ in
            Task { await vm.refresh() }
        }
    }

    @ViewBuilder private var filters: some View {
        TextField(L("Campaign"), text: $vm.filterCampaignId)
            .textFieldStyle(.symaira)
        let statusOptions: [(value: String, label: String)] = [("", L("All Statuses"))]
            + Self.statusFilters.map { ($0, StatusBadge.vocabulary[$0]?.label ?? $0) }
        Picker(L("Status"), selection: $vm.filterStatus) {
            ForEach(statusOptions.indices, id: \.self) { index in
                Text(statusOptions[index].label).tag(statusOptions[index].value)
            }
        }
        .pickerStyle(.menu)
        .labelsHidden()
        .fixedSize()
        .accessibilityLabel(L("Status"))
        TextField(L("Broker"), text: $vm.filterBrokerId)
            .textFieldStyle(.symaira)
    }

    private var requestsTable: some View {
        // The detail panel narrows the card to about 520 pt, so Jurisdiction is
        // only shown while the table has the full width; every column keeps an
        // explicit budget instead of clipping (#1413). Conditional columns need
        // macOS 14.4, so the two shapes are spelled out.
        Group {
            if selection == nil {
                Table(vm.requests, selection: $selection) {
                    TableColumn(L("ID")) { Text("\($0.id.plainDigits)") }
                        .width(min: 36, ideal: 44, max: 60)
                    TableColumn(L("Broker")) { Text($0.brokerId) }
                        .width(min: 80, ideal: 140)
                    TableColumn(L("Channel")) { Text($0.channelDisplay) }
                        .width(min: 64, ideal: 80)
                    TableColumn(L("Status")) { StatusBadge(status: $0.statusDisplay, compact: true) }
                        .width(min: StatusBadge.compactColumnWidth, ideal: StatusBadge.compactColumnWidth)
                    TableColumn(L("Jurisdiction")) { Text($0.jurisdiction) }
                        .width(min: 80, ideal: 110)
                    TableColumn(L("Deadline")) { request in
                        if let date = request.deadlineDate {
                            Text(date.formatted(.dateTime.month().day()))
                        } else {
                            Text("—").foregroundStyle(BrandColors.textMuted)
                        }
                    }
                    .width(min: 60, ideal: 80)
                }
            } else {
                Table(vm.requests, selection: $selection) {
                    TableColumn(L("ID")) { Text("\($0.id.plainDigits)") }
                        .width(min: 36, ideal: 44, max: 60)
                    TableColumn(L("Broker")) { Text($0.brokerId) }
                        .width(min: 72, ideal: 120)
                    TableColumn(L("Channel")) { Text($0.channelDisplay) }
                        .width(min: 60, ideal: 76)
                    TableColumn(L("Status")) { StatusBadge(status: $0.statusDisplay, compact: true) }
                        .width(min: StatusBadge.compactColumnWidth, ideal: StatusBadge.compactColumnWidth)
                    TableColumn(L("Deadline")) { request in
                        if let date = request.deadlineDate {
                            Text(date.formatted(.dateTime.month().day()))
                        } else {
                            Text("—").foregroundStyle(BrandColors.textMuted)
                        }
                    }
                    .width(min: 60, ideal: 80)
                }
            }
        }
        // Rows expose their actions on right-click; double-click opens the
        // details (POINTER-2, ACTION-9, #1412).
        .contextMenu(forSelectionType: RemovalRequest.ID.self) { ids in
            if let request = selectedRequest(in: ids) {
                Button(L("Show Details")) { openDetails(request) }
                Button(L("Filter by Broker")) { vm.filterBrokerId = request.brokerId }
                Button(L("Filter by Campaign")) { vm.filterCampaignId = request.campaignId }
            }
        } primaryAction: { ids in
            if let request = selectedRequest(in: ids) { openDetails(request) }
        }
        .frame(maxHeight: .infinity)
        .symairaCard()
    }

    private func selectedRequest(in ids: Set<RemovalRequest.ID>) -> RemovalRequest? {
        guard let id = ids.first else { return nil }
        return vm.requests.first { $0.id == id }
    }

    private func openDetails(_ request: RemovalRequest) {
        selection = request.id
        Task { await vm.loadEvents(for: request) }
    }

    private var pagination: some View {
        HStack {
            Text(String(format: L("Page %d of %d"), vm.page, vm.totalPages))
                .symairaText(.caption)
            Spacer()
            Button(L("Previous")) { vm.previousPage() }
                .symairaButtonStyle(.secondary)
                .disabled(!vm.hasPrevious)
            Button(L("Next")) { vm.nextPage() }
                .symairaButtonStyle(.secondary)
                .disabled(!vm.hasNext)
        }
    }

    @ViewBuilder
    private func detailPanel(request: RemovalRequest) -> some View {
        VStack(alignment: .leading, spacing: 16) {
            HStack {
                Text(String(format: L("Request #%d"), request.id))
                    .symairaText(.subheading)
                Spacer()
                Button {
                    selection = nil
                } label: {
                    SymairaIconView(.close)
                        .foregroundStyle(BrandColors.textMuted)
                }
                .buttonStyle(.plain)
                .help(L("Close request details"))
                .accessibilityLabel(L("Close request details"))
            }

            Group {
                detailRow(L("Broker"), request.brokerId)
                detailRow(L("Channel"), request.channelDisplay)
                detailRow(L("Jurisdiction"), request.jurisdiction)
                SymairaFormRow("Status") {
                    StatusBadge(status: request.statusDisplay)
                }
                if let deadline = request.deadlineAt {
                    detailRow(L("Deadline"), deadline.formattedDate)
                }
                if let sent = request.sentAt {
                    detailRow(L("Sent"), sent.formattedDate)
                }
                if let resolved = request.resolvedAt {
                    detailRow(L("Resolved"), resolved.formattedDate)
                }
                if let reminders = request.remindersSent, reminders > 0 {
                    detailRow(L("Reminders"), "\(reminders)")
                }
                if let level = request.escalationLevel, level > 0 {
                    detailRow(L("Escalation"), level == 1 ? L("Reminder") : L("DPA Complaint"))
                }
            }

            SymairaFormDivider()

            Text(L("Events"))
                .symairaText(.bodyEmphasized)

            switch vm.eventsState {
            case .idle, .loading:
                ProgressView(L("Loading events…"))

            case .failed(let message):
                HStack {
                    SymairaIconView(.warning, size: 12)
                        .foregroundStyle(BrandColors.overdue)
                        .symairaText(.caption)
                    Text(message)
                        .symairaText(.caption)
                    Button(L("Retry")) {
                        Task { await vm.loadEvents(for: request) }
                    }
                    .symairaButtonStyle(.secondary)
                    .controlSize(.small)
                }

            case .loaded:
                if vm.requestEvents.isEmpty {
                    Text(L("No events"))
                        .symairaText(.caption)
                } else {
                    ScrollView {
                        VStack(alignment: .leading, spacing: SymairaSpacing.small) {
                            ForEach(vm.requestEvents) { event in
                                HStack(alignment: .top, spacing: SymairaSpacing.small) {
                                    SymairaStatusDot(
                                        tone: eventTone(for: event.eventType),
                                        accessibilityLabel: event.eventType.replacingOccurrences(of: "_", with: " ").capitalized
                                    )
                                    .accessibilityHidden(true)
                                    .offset(y: 4)
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(event.eventType.replacingOccurrences(of: "_", with: " ").capitalized)
                                            .symairaText(.caption, respectsForeground: false)
                                            .foregroundStyle(BrandColors.textPrimary)
                                        Text(event.occurredAt.formattedDate)
                                            .symairaText(.caption)
                                        Text(String(format: L("Source: %@"), event.source))
                                            .symairaText(.caption)
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        .padding(SymairaSpacing.large)
        .background(SymairaTokens.surface)
    }

    private func eventTone(for eventType: String) -> SymairaTone {
        switch eventType.uppercased() {
        case "CONFIRMATION_RECEIVED": return .positive
        case "REJECTION_RECEIVED", "DEADLINE_REACHED": return .critical
        case "SENT", "REMINDER_SENT", "REBUTTAL_SENT": return .warning
        case "PLANNED": return .informative
        default: return .neutral
        }
    }

    private func detailRow(_ label: String, _ value: String) -> some View {
        SymairaFormRow(label) {
            Text(value)
                .symairaText(.callout)
                .textSelection(.enabled)
        }
    }
}

extension Color {
    /// Map an event type string to a display color.
    static func color(for eventType: String) -> Color {
        switch eventType.uppercased() {
        case "PLANNED": return BrandColors.planned
        case "SENT", "REMINDER_SENT", "REBUTTAL_SENT": return BrandColors.pending
        case "CONFIRMATION_RECEIVED": return BrandColors.confirmed
        case "REJECTION_RECEIVED": return BrandColors.rejected
        case "DEADLINE_REACHED": return BrandColors.overdue
        default: return BrandColors.textMuted
        }
    }
}
