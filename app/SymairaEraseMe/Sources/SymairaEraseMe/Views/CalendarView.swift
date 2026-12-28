import SwiftUI
import SymairaTheme

/// Calendar view: open requests grouped by the ISO week of their next
/// action or deadline within the selected horizon.
struct CalendarView: View {
    @StateObject private var vm = CalendarViewModel()
    @ObservedObject private var commands = AppCommandCenter.shared

    var body: some View {
        SymairaPage(
            title: L("Calendar"), subtitle: "Upcoming deadlines and next actions",
            maxWidth: PageLayout.maxWidth
        ) {
            SymairaSegmentedControl(
                L("Weeks"), selection: $vm.weeks,
                options: [(2, L("2 weeks")), (4, L("4 weeks")), (8, L("8 weeks")), (12, L("12 weeks"))])
            .frame(width: 420)
            Spacer()
            PageRefreshButton(title: L("Calendar"), refresh: vm.refresh)
        } content: {
            SymairaPageState(state: vm.state.pageState, loading: L("Loading calendar…"), retry: { Task { await vm.refresh() } }) { data in
                totalsSummary(data.totals)
                if data.weeks.isEmpty {
                    SymairaPageEmpty(
                        icon: .calendar,
                        title: L("Nothing Due"),
                        message: String(format: L("No open request has a deadline or next action in the next %d weeks."), data.horizonWeeks)
                    )
                } else {
                    ForEach(data.weeks) { week in
                        weekSection(week, asOf: data.asOf)
                    }
                }
            }
        }
        .task(id: vm.weeks) { await vm.refresh() }
        .onChange(of: commands.refreshToken) { _, _ in
            Task { await vm.refresh() }
        }
    }

    // The three label helpers below are pure string mappings, so they are
    // nonisolated and callable outside the main actor (#1393).
    /// Human-readable label for an escalation category identifier returned
    /// by the reporting backend. Unknown identifiers fall back to
    /// the raw key so the UI never crashes on a new backend category.
    nonisolated static func escalationLabel(for key: String) -> String {
        switch key {
        case "dpa_pending":
            return L("DPA pending")
        case "reminder":
            return L("Reminder")
        case "none", "":
            return L("No escalation")
        default:
            return key
        }
    }

    /// Readable marker kind: `next_action` -> "Next action".
    nonisolated static func markerLabel(for marker: String) -> String {
        switch marker {
        case "next_action": return L("Next action")
        case "deadline": return L("Deadline")
        default: return marker.replacingOccurrences(of: "_", with: " ").capitalized
        }
    }

    /// Readable date range for an ISO week id: `2026-W31` becomes
    /// "Jul 27 – Aug 2, 2026" in the system locale (#1414). An unparseable id
    /// is returned unchanged.
    nonisolated static func weekRangeLabel(_ weekID: String) -> String {
        let parts = weekID.split(separator: "-W", maxSplits: 1)
        guard parts.count == 2,
              let year = Int(parts[0]),
              let week = Int(parts[1]),
              (1...53).contains(week) else { return weekID }

        var calendar = Calendar(identifier: .iso8601)
        calendar.timeZone = .current
        var components = DateComponents()
        components.yearForWeekOfYear = year
        components.weekOfYear = week
        components.weekday = 2  // ISO weeks start on Monday
        guard let monday = calendar.date(from: components),
              let sunday = calendar.date(byAdding: .day, value: 6, to: monday) else {
            return weekID
        }

        let start = monday.formatted(.dateTime.month(.abbreviated).day())
        let end = sunday.formatted(.dateTime.month(.abbreviated).day().year())
        return "\(start) – \(end)"
    }

    /// Short date for a marker as stored: RFC 3339 or SQLite's UTC
    /// `yyyy-MM-dd HH:mm:ss`; the raw value when neither parses.
    nonisolated static func markerDate(_ value: String) -> String {
        guard let date = BackendDate.parse(value) else { return value }
        return date.formatted(.dateTime.day().month(.abbreviated).hour().minute())
    }

    private func totalsSummary(_ totals: CalendarTotals) -> some View {
        LazyVGrid(columns: [
            GridItem(.flexible()),
            GridItem(.flexible()),
            GridItem(.flexible()),
        ], spacing: SymairaSpacing.medium) {
            DashboardTileView(title: L("Entries"), value: totals.entries, icon: .list)
            DashboardTileView(
                title: L("Overdue"), value: totals.overdue, tone: .critical, icon: .warning)
            DashboardTileView(
                title: L("Weeks With Actions"), value: totals.weeksWithActions, icon: .calendar)
        }
    }

    private func weekSection(_ week: CalendarWeek, asOf: String?) -> some View {
        VStack(alignment: .leading, spacing: SymairaSpacing.small) {
            Text(Self.weekRangeLabel(week.week))
                .symairaText(.subheading)
            Table(week.entries) {
                TableColumn(L("Request")) { Text("\($0.requestId.plainDigits)") }
                    .width(64)
                TableColumn(L("Broker")) { Text($0.brokerId) }
                TableColumn(L("Due")) { entry in
                    VStack(alignment: .leading, spacing: 2) {
                        Text(Self.markerDate(entry.markerAt))
                        Text("\(Self.markerLabel(for: entry.marker)) · \(entry.relativeDay(asOf: asOf))")
                            // The role color would win over the overdue tint otherwise.
                            .symairaText(.caption, respectsForeground: false)
                            .foregroundStyle(entry.overdue ? BrandColors.overdue : BrandColors.textMuted)
                    }
                }
                .width(min: 160)
                TableColumn(L("Status")) {
                    StatusBadge(status: $0.currentStatus.flatMap { $0.isEmpty ? nil : $0 } ?? "UNKNOWN", compact: true)
                }
                .width(min: StatusBadge.compactColumnWidth, ideal: StatusBadge.compactColumnWidth)
                TableColumn(L("Escalation")) { Text(Self.escalationLabel(for: $0.escalationKey)) }
                    .width(min: 110)
            }
            .frame(minHeight: 100, idealHeight: CGFloat(min(week.entries.count, 8)) * 40 + 40)
        }
        .symairaCard()
    }
}
