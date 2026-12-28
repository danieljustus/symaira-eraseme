import AppKit
import SwiftUI
import SymairaTheme

@main
struct SymairaEraseMeApp: App {
    @StateObject private var serverManager = ServerManager(startsAutomatically: true)
    @AppStorage("symeraseme_appearance") private var appearance: SymairaAppearance = .system

    var body: some Scene {
        WindowGroup("Symaira EraseMe") {
            ContentView()
                .environmentObject(serverManager)
                .frame(minWidth: 900, minHeight: 600)
                .onAppear { appearance.apply() }
                .task { await serverManager.autoStartIfNeeded() }
                // Off by default; runs only after "Check on Launch" was switched on.
                .task { await AppUpdateModel.shared.checkOnLaunchIfEnabled() }
                .onChange(of: appearance) { _, value in value.apply() }
        }
        .symairaWorkspaceWindow()
        .defaultSize(width: 1200, height: 800)
        .commands {
            // ⌘1–⌘6 for the destinations, ⌘N for a campaign, ⌘R to refresh
            // (SHELL-9, KEY-1, #1412).
            SymairaCommands(
                destinations: ContentView.NavItem.sidebarItems.map {
                    ($0, $0.accessibilityName)
                },
                selection: Binding(
                    get: { AppCommandCenter.shared.destination },
                    set: { AppCommandCenter.shared.destination = $0 }))
            CommandGroup(replacing: .newItem) {
                Button(L("New Campaign")) { AppCommandCenter.shared.newCampaign() }
                    .keyboardShortcut("n", modifiers: .command)
            }
            CommandGroup(after: .toolbar) {
                Button(L("Refresh")) { AppCommandCenter.shared.refresh() }
                    .keyboardShortcut("r", modifiers: .command)
            }
            // Replace the dead system help item with the project documentation
            // (#1406).
            CommandGroup(replacing: .help) {
                Button(L("Symaira EraseMe Help")) {
                    guard let url = URL(
                        string: "https://github.com/danieljustus/symaira-eraseme#readme")
                    else { return }
                    NSWorkspace.shared.open(url)
                }
            }
        }

        Settings {
            SettingsView(serverManager: serverManager)
                .environmentObject(serverManager)
                .frame(width: 720, height: 680)
        }
    }
}

/// Root view with sidebar navigation.
struct ContentView: View {
    @EnvironmentObject var serverManager: ServerManager
    @Environment(\.openSettings) private var openSettings
    @ObservedObject private var commands = AppCommandCenter.shared
    @State private var selectedNav: NavItem
    @State private var sidebarLayout = SymairaSidebarState()
    @State private var topography = SymairaTopoModel()
    @StateObject private var notifications = AlertNotificationCoordinator()
    /// Status preselected from a dashboard attention tile, consumed on arrival.
    @State private var pendingRequestStatus: String?

    init(initialNavigation: NavItem = .dashboard) {
        _selectedNav = State(initialValue: initialNavigation)
    }

    enum NavItem: String, CaseIterable, Identifiable {
        case dashboard = "Dashboard"
        case alerts = "Alerts"
        case footprint = "Footprint"
        case campaigns = "Campaigns"
        case requests = "Requests"
        case brokers = "Brokers"
        case calendar = "Calendar"
        case manualTasks = "Manual Tasks"

        var id: String { rawValue }

        // Settings opens a separate native window, never a sidebar destination.
        static var sidebarItems: [Self] { allCases }

        /// Accessibility name surfaced as the sidebar button's label so
        /// VoiceOver users can distinguish the product destinations.
        var accessibilityName: String { L(rawValue) }

        var icon: SymairaIcon {
            switch self {
            case .dashboard: return .dashboard
            case .alerts: return .shieldAlert
            case .footprint: return .fingerprint
            case .campaigns: return .announcement
            case .requests: return .mail
            case .brokers: return .team
            case .calendar: return .calendar
            case .manualTasks: return .checklist
            }
        }
    }

    var body: some View {
        SymairaWorkspace(
            sidebar: $sidebarLayout,
            topography: selectedNav == .dashboard ? topography : nil,
            navigation: { showsLabels in sidebar(showsLabels: showsLabels) },
            content: {
                detail.font(SymairaTypography.body)
                    .accessibilityElement(children: .contain)
                    .accessibilityIdentifier("eraseme-content-\(selectedNav.id)")
            }
        )
        .tint(SymairaTokens.selected)
        .toolbar {
            SymairaWorkspaceToolbar(sidebar: $sidebarLayout) {
                openSettings()
            }
        }
        // The Navigate menu writes the selection here (#1412).
        .onChange(of: commands.destination) { _, destination in
            selectedNav = destination
        }
        // While the app runs, deliver one macOS notification per pending alert
        // marker when the user enabled that channel (#1457).
        .task {
            while !Task.isCancelled {
                if serverManager.mcpReachable {
                    await notifications.checkOnce()
                }
                try? await Task.sleep(for: .seconds(60))
            }
        }
    }

    private func sidebar(showsLabels: Bool) -> some View {
        VStack(alignment: showsLabels ? .leading : .center, spacing: SymairaSpacing.large) {
            HStack(spacing: SymairaSpacing.small) {
                SymairaIconView(.productEraseme)
                    .foregroundStyle(SymairaTokens.ink2)
                    .frame(width: 32, height: 36)
                    .accessibilityHidden(true)
                if showsLabels {
                    Text(L("EraseMe"))
                        .symairaText(.heading)
                }
            }
            .padding(.bottom, SymairaSpacing.small)

            ScrollView {
                VStack(spacing: SymairaSpacing.xSmall) {
                    ForEach(NavItem.sidebarItems) { item in
                        SymairaNavigationButton(
                            item.accessibilityName, icon: item.icon,
                            isSelected: selectedNav == item, showsLabel: showsLabels
                        ) {
                            selectedNav = item
                            // Keep the menu's selection in sync, so choosing the
                            // same destination again still navigates.
                            commands.destination = item
                        }
                        .accessibilityIdentifier("eraseme-nav-\(item.id)")
                    }
                }
                .padding(3)
            }

            Divider().overlay(SymairaTokens.line)
            // Shared reachability remains authoritative, including external servers.
            if showsLabels {
                SymairaStatusLabel(engineStatus.label, tone: engineStatus.tone)
                    .padding(.horizontal, SymairaSpacing.small)
            } else {
                SymairaStatusDot(
                    tone: engineStatus.tone,
                    accessibilityLabel: engineStatus.label
                )
            }
        }
        .padding(SymairaSpacing.medium)
        .frame(maxHeight: .infinity)
    }

    /// Sidebar engine state: connected, rejected by the server, starting or offline.
    private var engineStatus: (label: String, tone: SymairaTone) {
        switch serverManager.mcpConnectionStatus {
        case .connected:
            return (L("Removal engine connected"), .positive)
        case .unauthorized:
            // The server is up but our token was rejected (#1402).
            return (L("Removal engine rejected the app"), .critical)
        case .unreachable where serverManager.isStarting:
            return (L("Starting removal engine…"), .neutral)
        case .unreachable:
            return (L("Removal engine offline"), .critical)
        }
    }

    /// No page can load before the engine answers. When it did not start, the
    /// reason is known here, while a page could only call it unreachable.
    @ViewBuilder
    private var detail: some View {
        if serverManager.isStarting {
            ProgressView(L("Starting removal engine…"))
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        } else if let error = serverManager.lastError, !serverManager.mcpReachable {
            SymairaPage(title: selectedNav.accessibilityName, maxWidth: PageLayout.maxWidth) {
                EmptyView()
            } content: {
                SymairaPageState(
                    state: SymairaPageLoadState<Void>.failed(error), loading: "",
                    retry: { Task { await serverManager.startAndWait() } }
                ) { _ in }
            }
        } else {
            page
        }
    }

    @ViewBuilder
    private var page: some View {
        switch selectedNav {
        case .dashboard:
            DashboardView(
                openStatus: { status in
                    pendingRequestStatus = status
                    selectedNav = .requests
                },
                openAlerts: { selectedNav = .alerts }
            )
        case .alerts:
            AlertsView()
        case .footprint:
            FootprintView()
        case .campaigns:
            CampaignsView()
        case .requests:
            RequestsView(initialStatusFilter: pendingRequestStatus) {
                pendingRequestStatus = nil
            }
        case .brokers:
            BrokersView()
        case .calendar:
            CalendarView()
        case .manualTasks:
            ManualTasksView()
        }
    }
}
