import SwiftUI
import SymairaTheme

/// Breach alerts page (#1456): unresolved/resolved switch with counts, sort
/// picker, rows and a native detail sheet.
struct AlertsView: View {
    @StateObject private var vm = AlertsViewModel()
    @ObservedObject private var commands = AppCommandCenter.shared
    @State private var selectedRow: BreachAlert.ID?
    @State private var selectedAlert: BreachAlert?

    var body: some View {
        SymairaPage(
            title: L("Alerts"),
            subtitle: L("Breach alerts for your monitored addresses"),
            scrolls: false,
            maxWidth: PageLayout.maxWidth
        ) {
            SymairaSegmentedControl(
                L("Alert State"),
                selection: $vm.stateFilter,
                options: [
                    (AlertsViewModel.unresolvedFilter,
                     String(format: L("Unresolved (%d)"), vm.unresolvedCount)),
                    (AlertsViewModel.resolvedFilter,
                     String(format: L("Resolved (%d)"), vm.resolvedCount)),
                ])
            .frame(width: 360)

            Picker(L("Sort By"), selection: $vm.sort) {
                Text(L("Highest Risk")).tag(AlertsViewModel.riskSort)
                Text(L("Newest First")).tag(AlertsViewModel.dateSort)
            }
            .pickerStyle(.menu)
            .labelsHidden()
            .accessibilityLabel(L("Sort By"))

            Spacer()
            PageRefreshButton(title: L("Alerts"), refresh: vm.refresh)
        } content: {
            if let notice = vm.actionNotice {
                SymairaNotice(message: notice, tone: .positive)
            }
            if let error = vm.actionError {
                SymairaNotice(message: error, tone: .critical)
            }
            SymairaPageState(
                state: vm.state.pageState, loading: L("Loading alerts…"),
                retry: { Task { await vm.refresh() } }
            ) { _ in
                if vm.displayedAlerts.isEmpty {
                    SymairaPageEmpty(
                        icon: .shieldAlert,
                        title: vm.emptyTitle,
                        message: vm.emptyMessage
                    )
                } else {
                    alertsTable
                }
            }
        }
        .task { await vm.refresh() }
        .onChange(of: commands.refreshToken) { _, _ in
            Task { await vm.refresh() }
        }
        .sheet(item: $selectedAlert) { alert in
            detailSheet(alert)
        }
    }

    // MARK: - Table

    private var alertsTable: some View {
        VStack(alignment: .leading, spacing: SymairaSpacing.small) {
            Table(vm.displayedAlerts, selection: $selectedRow) {
                TableColumn(L("Risk")) { alert in
                    riskCell(alert)
                }
                .width(min: 104, ideal: 116)
                TableColumn(L("Breach")) { alert in
                    Text(alert.breach)
                        .symairaText(.callout)
                        .lineLimit(1)
                }
                .width(min: 120, ideal: 160)
                TableColumn(L("Service")) { alert in
                    Text(alert.serviceDisplay)
                        .symairaText(.callout)
                        .lineLimit(1)
                }
                .width(min: 96, ideal: 130)
                TableColumn(L("Address")) { alert in
                    Text(alert.address)
                        .symairaText(.callout)
                        .lineLimit(1)
                }
                .width(min: 130, ideal: 180)
                TableColumn(L("Discovered")) { alert in
                    Text(alert.discoveredDate.formatted(.dateTime.year().month().day()))
                        .symairaText(.caption)
                        .monospacedDigit()
                }
                .width(min: 84, ideal: 96)
                TableColumn(L("Actions")) { alert in
                    Button(L("Details")) { selectedAlert = alert }
                        .symairaButtonStyle(.secondary)
                        .accessibilityLabel(String(format: L("Details for %@"), alert.breach))
                }
                .width(min: 72, ideal: 80)
            }
            .contextMenu(forSelectionType: BreachAlert.ID.self) { ids in
                if let alert = alert(in: ids) {
                    Button(L("Details")) { selectedAlert = alert }
                    if alert.isUnresolved {
                        Button(L("Resolve Alert")) {
                            Task { await vm.resolve(alert) }
                        }
                    } else {
                        Button(L("Reopen Alert")) {
                            Task { await vm.reopen(alert) }
                        }
                    }
                }
            } primaryAction: { ids in
                if let alert = alert(in: ids) { selectedAlert = alert }
            }
            .frame(maxHeight: .infinity)
        }
        .symairaCard()
    }

    private func alert(in ids: Set<BreachAlert.ID>) -> BreachAlert? {
        guard let id = ids.first else { return nil }
        return vm.displayedAlerts.first { $0.id == id }
    }

    private func riskCell(_ alert: BreachAlert) -> some View {
        HStack(spacing: SymairaSpacing.xSmall) {
            SymairaIconView(Self.riskIcon(alert.risk), size: 12)
                .foregroundStyle(Self.riskTone(alert.risk).foreground)
            Text(alert.riskDisplay)
                .symairaText(.caption, respectsForeground: false)
                .foregroundStyle(Self.riskTone(alert.risk).foreground)
        }
        .accessibilityElement(children: .combine)
        .accessibilityLabel(alert.riskDisplay)
        .help(alert.riskDisplay)
    }

    static func riskTone(_ risk: String) -> SymairaTone {
        switch risk.lowercased() {
        case "high": return .critical
        case "medium": return .warning
        case "low": return .positive
        default: return .neutral
        }
    }

    static func riskIcon(_ risk: String) -> SymairaIcon {
        switch risk.lowercased() {
        case "high": return .shieldAlert
        case "medium": return .warning
        case "low": return .info
        default: return .info
        }
    }

    // MARK: - Detail Sheet

    private func detailAlert(_ fallback: BreachAlert) -> BreachAlert {
        if let detail = vm.detail, detail.id == fallback.id { return detail }
        return fallback
    }

    private func detailSheet(_ fallback: BreachAlert) -> some View {
        let alert = detailAlert(fallback)
        return NavigationStack {
            Form {
                Section(L("Breach")) {
                    LabeledContent(L("Risk")) {
                        HStack(spacing: SymairaSpacing.xSmall) {
                            SymairaIconView(Self.riskIcon(alert.risk), size: 12)
                                .foregroundStyle(Self.riskTone(alert.risk).foreground)
                            Text(alert.riskDisplay)
                                .symairaText(.callout, respectsForeground: false)
                                .foregroundStyle(Self.riskTone(alert.risk).foreground)
                        }
                        .accessibilityElement(children: .combine)
                        .accessibilityLabel(alert.riskDisplay)
                    }
                    LabeledContent(L("Breach")) {
                        Text(alert.breach).symairaText(.callout)
                    }
                    LabeledContent(L("Service")) {
                        Text(alert.serviceDisplay).symairaText(.callout)
                    }
                    LabeledContent(L("Affected Address")) {
                        Text(alert.address).symairaText(.callout)
                    }
                    LabeledContent(L("Breach Date")) {
                        Text(alert.breachDate).symairaText(.callout)
                    }
                    LabeledContent(L("Discovered")) {
                        Text(alert.discoveredDate.formatted(.dateTime.year().month().day()))
                            .symairaText(.callout)
                    }
                    LabeledContent(L("Records")) {
                        Text(alert.records.plainDigits).symairaText(.callout).monospacedDigit()
                    }
                    LabeledContent(L("Password Risk")) {
                        Text(alert.passwordRisk).symairaText(.callout)
                    }
                    LabeledContent(L("Sources")) {
                        Text(alert.sources.isEmpty ? L("Not reported") : alert.sources.joined(separator: ", "))
                            .symairaText(.caption)
                    }
                }
                Section(L("Description")) {
                    Text(alert.description.isEmpty ? L("No description available.") : alert.description)
                        .symairaText(.secondary)
                }
                Section(L("Exposed Data")) {
                    if alert.classes.isEmpty {
                        Text(L("No exposed data classes reported."))
                            .symairaText(.caption)
                    } else {
                        Text(alert.classes.joined(separator: " · "))
                            .symairaText(.callout)
                    }
                }
                Section(L("Remediation Steps")) {
                    if alert.steps.isEmpty {
                        Text(L("No remediation steps yet."))
                            .symairaText(.caption)
                    } else {
                        ForEach(alert.steps) { step in
                            HStack(spacing: SymairaSpacing.small) {
                                SymairaIconView(step.done ? .success : .pending, size: 12)
                                    .foregroundStyle(step.done ? SymairaTone.positive.foreground : SymairaTone.warning.foreground)
                                Text(step.text)
                                    .symairaText(.callout)
                            }
                            .accessibilityElement(children: .combine)
                            .accessibilityLabel(String(
                                format: step.done ? L("%@: done") : L("%@: open"), step.text))
                        }
                    }
                    Button(L("Create Tasks")) {
                        Task {
                            await vm.createTasks(alert)
                        }
                    }
                    .symairaButtonStyle(.secondary)
                    .disabled(vm.isUpdating || alert.steps.isEmpty)
                }
                if let error = vm.detailError {
                    Section {
                        SymairaNotice(message: error, tone: .critical)
                    }
                }
            }
            .formStyle(.grouped)
            .symairaControlTier(.workbench)
            .navigationTitle(L("Alert Details"))
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L("Close")) { selectedAlert = nil }
                        .symairaButtonStyle(.secondary)
                        .symairaToolbarItem()
                        .accessibilityIdentifier("symaira.sheet.dismiss")
                }
                ToolbarItem(placement: .confirmationAction) {
                    if alert.isUnresolved {
                        Button(L("Resolve Alert")) {
                            Task {
                                await vm.resolve(alert)
                                if vm.actionError == nil { selectedAlert = nil }
                            }
                        }
                        .symairaButtonStyle(.primary)
                        .symairaToolbarItem()
                        .disabled(vm.isUpdating)
                        .accessibilityIdentifier("symaira.sheet.primary")
                    } else {
                        Button(L("Reopen Alert")) {
                            Task {
                                await vm.reopen(alert)
                                if vm.actionError == nil { selectedAlert = nil }
                            }
                        }
                        .symairaButtonStyle(.primary)
                        .symairaToolbarItem()
                        .disabled(vm.isUpdating)
                        .accessibilityIdentifier("symaira.sheet.primary")
                    }
                }
            }
        }
        .frame(width: 580, height: 640)
        .task {
            await vm.openDetail(id: alert.id)
        }
    }
}
