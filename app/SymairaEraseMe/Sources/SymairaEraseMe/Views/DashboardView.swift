import SwiftUI
import SymairaTheme
import Charts

/// Main dashboard view showing summary cards, status breakdown, campaigns, broker grid, and events.
struct DashboardView: View {
    @EnvironmentObject private var serverManager: ServerManager
    @StateObject private var vm = DashboardViewModel()
    @ObservedObject private var commands = AppCommandCenter.shared
    /// Product-owned navigation: a tile can open Requests with a status filter.
    private var openStatus: ((String) -> Void)?
    /// Link from the monitoring card to the Alerts destination (#1455).
    private var openAlerts: (() -> Void)?
    @State private var showingAssets = false
    @Environment(\.openSettings) private var openSettings

    init(openStatus: ((String) -> Void)? = nil, openAlerts: (() -> Void)? = nil) {
        self.openStatus = openStatus
        self.openAlerts = openAlerts
    }

    var body: some View {
        SymairaPage(
            title: L("Dashboard"),
            subtitle: vm.data.map { String(format: L("Generated %@"), $0.generatedAt.formattedDate) }
                ?? L("Overview of your removal requests"),
            maxWidth: PageLayout.maxWidth
        ) {
            Spacer()
            PageRefreshButton(title: L("Dashboard"), refresh: vm.refresh)
        } content: {
            SymairaPageState(state: vm.state.pageState, loading: L("Loading dashboard…"), retry: { Task { await vm.refresh() } }) { data in
                if data.totalRequests == 0 {
                    SetupSteps(identity: serverManager.identity, mail: serverManager.mailAccount)
                    monitoringCard
                } else {
                    monitoringCard
                    summaryCards
                    statusBreakdownChart
                    campaignsSection
                    brokerGrid
                    recentEvents
                }
            }
        }
        .task {
            await vm.refresh()
            await vm.loadBrokerNames()
        }
        .onChange(of: serverManager.mcpReachable) { _, reachable in
            Task { await vm.reachabilityChanged(reachable) }
        }
        .onChange(of: commands.refreshToken) { _, _ in
            Task { await vm.refresh() }
        }
        .sheet(isPresented: $showingAssets) {
            MonitoringAssetsView()
        }
    }

    // MARK: - Breach Monitoring Card

    /// Breach monitoring summary (#1455): unresolved alerts link to the alerts
    /// page, monitored assets by kind and the last check time. When monitoring
    /// is off an explanatory empty state replaces zero counts.
    private var monitoringCard: some View {
        let card = vm.monitoringCard
        return VStack(alignment: .leading, spacing: SymairaSpacing.small) {
            HStack {
                Text(L("Breach Monitoring"))
                    .symairaText(.subheading)
                Spacer()
                if card.isEnabled {
                    Button(L("Manage Assets")) { showingAssets = true }
                        .symairaButtonStyle(.secondary)
                    Button(L("View Alerts")) { openAlerts?() }
                        .symairaButtonStyle(.secondary)
                        .accessibilityLabel(String(format: L("View Alerts (%d unresolved)"), card.unresolved))
                } else {
                    Button(L("Open Settings")) { openSettings() }
                        .symairaButtonStyle(.secondary)
                }
            }
            if let error = vm.monitoringError {
                SymairaNotice(message: error, tone: .critical)
            } else if card.isEnabled {
                LazyVGrid(
                    columns: Array(repeating: GridItem(.flexible(), spacing: SymairaSpacing.medium), count: 3),
                    spacing: SymairaSpacing.medium
                ) {
                    DashboardTileView(
                        title: L("Unresolved Alerts"), value: card.unresolved,
                        tone: card.unresolved > 0 ? .warning : .positive,
                        icon: card.unresolved > 0 ? .warning : .success, detail: nil)
                    DashboardTileView(
                        title: L("Monitored Emails"), value: card.emailAssets,
                        tone: .neutral, icon: .mail, detail: nil)
                    DashboardTileView(
                        title: L("Monitored Usernames"), value: card.usernameAssets,
                        tone: .neutral, icon: .user, detail: nil)
                }
                LabeledContent(L("Last Check")) {
                    if let date = card.lastCheckedDate {
                        Text(date.formatted(.dateTime.year().month().day().hour().minute()))
                            .symairaText(.caption)
                    } else {
                        Text(L("Not checked yet"))
                            .symairaText(.caption)
                    }
                }
                if card.resolved > 0 {
                    Text(String(format: L("%d resolved alerts"), card.resolved))
                        .symairaText(.caption)
                }
            } else {
                // A caption, not a page-sized empty state: monitoring is off by
                // default, and that pushed the request figures down (STATE-2).
                Text(L("Turn on breach monitoring in Settings to check your email addresses and usernames for data breaches."))
                    .symairaText(.caption)
            }
        }
        .symairaCard()
        .topoProtected(hill: true)
    }

    // MARK: - Summary Tiles

    private var summaryCards: some View {
        // Three columns: the six tiles form two rows of three (LAYOUT-8).
        LazyVGrid(
            columns: Array(repeating: GridItem(.flexible(), spacing: SymairaSpacing.medium), count: 3),
            spacing: SymairaSpacing.medium
        ) {
            ForEach(vm.summaryTiles) { tile in
                DashboardTileView(tile: tile) {
                    guard let status = tile.statusFilter else { return }
                    openStatus?(status)
                }
            }
        }
    }

    // MARK: - Status Breakdown Chart

    private var statusBreakdownChart: some View {
        VStack(alignment: .leading, spacing: SymairaSpacing.small) {
            HStack {
                Text(L("Status Breakdown"))
                    .symairaText(.subheading)
                Spacer()
                // Overdue is a deadline flag, never a status bar in this chart.
                if vm.overdue > 0 {
                    SymairaBadge(
                        String(format: L("%d overdue"), vm.overdue),
                        tone: .critical, icon: .warning
                    )
                }
            }

            let visible = vm.statusBreakdown.filter { $0.count > 0 }
            Chart(visible) { item in
                BarMark(
                    x: .value("Count", item.count),
                    y: .value("Status", item.label)
                )
                .foregroundStyle(BrandColors.color(for: item.status))
                // VoiceOver reads "<status>, <count>" (#1412).
                .accessibilityLabel(item.label)
                .accessibilityValue(item.count.plainDigits)
                .annotation(position: .trailing, alignment: .leading, spacing: 4) {
                    Text(item.count.plainDigits)
                        .symairaText(.caption)
                        .monospacedDigit()
                }
            }
            .chartXAxis(.hidden)
            .chartYAxis {
                AxisMarks { value in
                    AxisValueLabel()
                        .foregroundStyle(BrandColors.textSecondary)
                }
            }
            .frame(height: CGFloat(max(1, visible.count) * 34 + 20))
        }
        .symairaCard()
        .topoProtected(hill: true)
    }

    // MARK: - Campaigns Table

    private var campaignsSection: some View {
        VStack(alignment: .leading, spacing: SymairaSpacing.small) {
            Text(L("Campaigns"))
                .symairaText(.subheading)

            if let campaigns = vm.data?.campaigns, !campaigns.isEmpty {
                // Five narrow columns instead of seven: the old table clipped
                // at the minimum window width (#1341). Counts are merged and
                // every figure keeps its text label.
                Table(campaigns) {
                    TableColumn(L("Campaign")) { Text($0.id).lineLimit(1) }
                        .width(min: 80, ideal: 110)
                    TableColumn(L("Total")) { Text("\($0.total.plainDigits)").monospacedDigit() }
                        .width(min: 50, ideal: 60, max: 80)
                    TableColumn(L("In Flight")) {
                        Text("\($0.inProgress.plainDigits)")
                            .monospacedDigit()
                    }
                    .width(min: 60, ideal: 70, max: 90)
                    TableColumn(L("Confirmed")) {
                        Text("\($0.confirmed.plainDigits)")
                            .foregroundStyle(BrandColors.confirmed)
                            .monospacedDigit()
                    }
                    .width(min: 70, ideal: 80, max: 100)
                    TableColumn(L("Needs Attention")) { campaign in
                        CampaignAttention(campaign: campaign)
                    }
                    .width(min: 210)
                }
                // Inside the page's scroll view a Table without a height
                // collapses to nothing: header and rows were clipped away.
                // Same sizing as the calendar's week tables.
                .frame(minHeight: 60, idealHeight: CGFloat(min(campaigns.count, 8)) * 24 + 36)
            } else {
                Text(L("No campaigns yet"))
                    .foregroundStyle(BrandColors.textMuted)
                    .padding(.vertical, 8)
            }
        }
        .symairaCard()
        .topoProtected(hill: true)
    }

    // MARK: - Broker Status Grid

    private var brokerGrid: some View {
        VStack(alignment: .leading, spacing: SymairaSpacing.small) {
            Text(L("Broker Status"))
                .symairaText(.subheading)

            if let brokerStatus = vm.data?.brokerStatus, !brokerStatus.isEmpty {
                let columns = [
                    GridItem(.adaptive(minimum: 180, maximum: 280), spacing: SymairaSpacing.medium)
                ]
                LazyVGrid(columns: columns, spacing: SymairaSpacing.medium) {
                    ForEach(brokerStatus.prefix(20)) { broker in
                        // Registry names come from the broker catalogue; the
                        // id-derived words stay only as a fallback (#1407).
                        BrokerStatusCard(
                            broker: broker,
                            displayName: vm.brokerNames[broker.brokerId]
                                ?? RegistryFacets.displayName(broker.brokerId))
                    }
                }
            } else {
                Text(L("No broker data"))
                    .foregroundStyle(BrandColors.textMuted)
                    .padding(.vertical, 8)
            }
        }
        .symairaCard()
        .topoProtected(hill: true)
    }

    // MARK: - Recent Events Timeline

    private var recentEvents: some View {
        VStack(alignment: .leading, spacing: SymairaSpacing.small) {
            Text(L("Recent Events"))
                .symairaText(.subheading)

            if let events = vm.data?.recentEvents, !events.isEmpty {
                // The backend labels nearly every event `system`; show the
                // column only when it actually distinguishes rows (#1341).
                let showsSource = events.contains { $0.source.lowercased() != "system" }
                VStack(spacing: 0) {
                    ForEach(Array(events.prefix(15))) { event in
                        EventRow(event: event, showsSource: showsSource)
                        if event.id != events.prefix(15).last?.id {
                            SymairaFormDivider()
                        }
                    }
                }
            } else {
                Text(L("No recent events"))
                    .foregroundStyle(BrandColors.textMuted)
                    .padding(.vertical, 8)
            }
        }
        .symairaCard()
        .topoProtected(hill: true)
    }
}

// MARK: - Subviews

/// What needs a look in one campaign; every figure keeps its text label.
struct CampaignAttention: View {
    let campaign: DashboardCampaign

    var body: some View {
        HStack(spacing: SymairaSpacing.xSmall) {
            if campaign.rejected > 0 {
                Label(String(format: L("%d rejected"), campaign.rejected), symairaIcon: .failure, size: 12)
                    .foregroundStyle(BrandColors.rejected)
            }
            if campaign.sendFailed > 0 {
                Label(String(format: L("%d send failed"), campaign.sendFailed), symairaIcon: .failure, size: 12)
                    .foregroundStyle(BrandColors.rejected)
            }
            if campaign.overdue > 0 {
                Label(String(format: L("%d overdue"), campaign.overdue), symairaIcon: .warning, size: 12)
                    .foregroundStyle(BrandColors.overdue)
            }
            if campaign.rejected == 0 && campaign.sendFailed == 0 && campaign.overdue == 0 {
                Text("—").foregroundStyle(BrandColors.textMuted)
            }
        }
        .symairaText(.caption)
    }
}

/// A native `LabeledContent` summary value. CoreKit 0.28.0 deprecates
/// `SymairaStatTile` (UI catalog E33), and `gui-review.py` flags every use.
struct DashboardTileView: View {
    let tile: DashboardSummaryTile
    var action: (() -> Void)?

    init(tile: DashboardSummaryTile, action: (() -> Void)? = nil) {
        self.tile = tile
        self.action = action
    }

    /// Summary value for pages that only need the shared tile look, not a
    /// dashboard navigation target (#1414).
    init(
        title: String, value: Int, tone: SymairaTone = .neutral,
        icon: SymairaIcon = .chart, detail: String? = nil
    ) {
        self.tile = DashboardSummaryTile(
            id: title, title: title, value: value, tone: tone, icon: icon,
            detail: detail, statusFilter: nil)
        self.action = nil
    }

    var body: some View {
        let content = VStack(alignment: .leading, spacing: SymairaSpacing.xSmall) {
            LabeledContent {
                Text(tile.value.plainDigits)
                    .font(SymairaTypography.stat)
                    .foregroundStyle(tile.tone.foreground)
                    .monospacedDigit()
            } label: {
                HStack(spacing: SymairaSpacing.xSmall) {
                    if tile.isAttention {
                        SymairaIconView(tile.icon, size: 12)
                            .foregroundStyle(tile.tone.foreground)
                    }
                    Text(tile.title)
                        .symairaText(.caption, respectsForeground: false)
                        .foregroundStyle(tile.isAttention ? tile.tone.foreground : BrandColors.textSecondary)
                }
            }
            Text(tile.detail ?? " ")
                .symairaText(.caption, respectsForeground: false)
                .foregroundStyle(tile.isAttention ? tile.tone.foreground : BrandColors.textMuted)
                .lineLimit(1)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .symairaCard()
        .topoProtected(hill: true)

        if let action {
            Button(action: action) { content }
                .buttonStyle(.plain)
                .accessibilityLabel(String(format: L("%@: %d. Show %@ requests"), tile.title, tile.value, tile.title.lowercased()))
        } else {
            content
                .accessibilityElement(children: .combine)
                .accessibilityLabel(String(format: L("%@: %d"), tile.title, tile.value))
        }
    }
}

struct BrokerStatusCard: View {
    let broker: BrokerStatus
    /// Registry name for the broker id, or a readable fallback.
    var displayName: String = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(displayName.isEmpty ? RegistryFacets.displayName(broker.brokerId) : displayName)
                .symairaText(.bodyEmphasized)
                .lineLimit(1)
            HStack(spacing: SymairaSpacing.small) {
                if broker.confirmed > 0 {
                    Label(String(format: L("%d confirmed"), broker.confirmed), symairaIcon: .success, size: 12)
                        .foregroundStyle(BrandColors.confirmed)
                        .symairaText(.caption)
                }
                if broker.pending > 0 {
                    // `pending` includes planned requests, so it is "open", not
                    // the sent-and-unresolved "In Progress" of the tile (#1401).
                    Label(String(format: L("%d open"), broker.pending), symairaIcon: .pending, size: 12)
                        .foregroundStyle(BrandColors.pending)
                        .symairaText(.caption)
                }
                if broker.overdue > 0 {
                    Label(String(format: L("%d overdue"), broker.overdue), symairaIcon: .warning, size: 12)
                        .foregroundStyle(BrandColors.overdue)
                        .symairaText(.caption)
                }
                if broker.rejected > 0 {
                    Label(String(format: L("%d rejected"), broker.rejected), symairaIcon: .failure, size: 12)
                        .foregroundStyle(BrandColors.rejected)
                        .symairaText(.caption)
                }
            }
            Text(String(format: L("%d total"), broker.total))
                .symairaText(.caption)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .symairaCard(padding: SymairaSpacing.medium)
    }
}

struct EventRow: View {
    let event: RecentEvent
    var showsSource: Bool = true

    var body: some View {
        HStack(spacing: SymairaSpacing.medium) {
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: SymairaSpacing.xSmall) {
                    if event.isSendFailure {
                        SymairaIconView(.failure, size: 12)
                            .foregroundStyle(SymairaTokens.critical)
                    }
                    Text(event.displayLabel)
                        .symairaText(.callout, respectsForeground: false)
                        .foregroundStyle(event.isSendFailure ? SymairaTokens.critical : BrandColors.textPrimary)
                }
                if let brokerId = event.brokerId {
                    Text(RegistryFacets.displayName(brokerId))
                        .symairaText(.caption, respectsForeground: false)
                        .foregroundStyle(BrandColors.textPrimary)
                }
            }
            Spacer()
            VStack(alignment: .trailing, spacing: 2) {
                if showsSource {
                    Text(event.source)
                        .symairaText(.caption)
                }
                if let date = event.occurredDate {
                    Text(date.formatted(.relative(presentation: .named)))
                        .symairaText(.caption)
                } else {
                    Text(event.occurredAt.formattedDate)
                        .symairaText(.caption)
                }
            }
        }
        .padding(.vertical, 6)
    }
}

// MARK: - Date Formatting Helpers

extension String {
    var formattedDate: String {
        guard let date = BackendDate.parse(self) else { return self }
        return date.formatted(.dateTime.month().day().hour().minute())
    }
}
