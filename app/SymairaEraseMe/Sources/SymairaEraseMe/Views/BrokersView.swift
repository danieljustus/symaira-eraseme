import SwiftUI
import SymairaTheme

/// Brokers view — browse and filter the broker registry.
struct BrokersView: View {
    @StateObject private var vm = BrokersViewModel()
    @ObservedObject private var commands = AppCommandCenter.shared
    @State private var sortOrder = [KeyPathComparator(\Broker.name)]
    @State private var selection: Broker.ID?

    var body: some View {
        // The registry has 1,273 rows, so the table scrolls and the page does
        // not (LAYOUT-4, LAYOUT-5, #1415).
        SymairaPage(title: L("Brokers"), subtitle: vm.subtitle, scrolls: false, maxWidth: PageLayout.maxWidth) {
            filterFields
            Spacer(minLength: 0)
            PageRefreshButton(title: L("Brokers"), refresh: vm.refresh)
        } content: {
            SymairaPageState(state: vm.state.pageState, loading: L("Loading brokers…"), retry: { Task { await vm.refresh() } }) { _ in
                if vm.filteredBrokers.isEmpty {
                    SymairaPageEmpty(
                        icon: .team,
                        title: L("No Brokers Found"),
                        message: L("Adjust filters or check the broker registry.")
                    )
                } else {
                    BrokersTable(brokers: vm.filteredBrokers, selection: $selection, sortOrder: $sortOrder) {
                        vm.selectedBroker = $0
                    }
                }
            }
        }
        // Filters apply on change, like every other page; no separate Apply step.
        .task(id: "\(vm.filterJurisdiction)|\(vm.filterPriority)|\(vm.filterCategory)") { await vm.refresh() }
        .onChange(of: commands.refreshToken) { _, _ in
            Task { await vm.refresh() }
        }
        .sheet(item: $vm.selectedBroker) { broker in
            brokerDetailSheet(broker)
        }
    }

    /// One row that always fits the minimum window: each native menu picker carries its
    /// own name as the label, so the toolbar zone never wraps.
    private var filterFields: some View {
        HStack(spacing: SymairaSpacing.medium) {
            TextField(L("Search…"), text: $vm.searchText)
                .textFieldStyle(.symaira)
            // Options come from the registry: a fixed list offered law names as
            // jurisdictions and missed the "other" category (#1313).
            filterMenu(
                L("Jurisdiction"), selection: $vm.filterJurisdiction,
                options: RegistryFacets.options(vm.facets.jurisdictions, all: L("Jurisdiction")))
            filterMenu(
                L("Category"), selection: $vm.filterCategory,
                options: RegistryFacets.options(vm.facets.categories, all: L("Category")))
            filterMenu(
                L("Priority"), selection: $vm.filterPriority,
                options: RegistryFacets.options(vm.facets.priorities, all: L("Priority")))
        }
    }

    /// Native menu picker (UI catalog E06/E09). The first option is the unfiltered
    /// default, so the menu reads as its own placeholder until a choice is made; the
    /// hidden label names the control for VoiceOver without repeating the text.
    private func filterMenu(
        _ title: String, selection: Binding<String>, options: [(value: String, label: String)]
    ) -> some View {
        Picker(title, selection: selection) {
            ForEach(options.indices, id: \.self) { index in
                Text(options[index].label).tag(options[index].value)
            }
        }
        .pickerStyle(.menu)
        .labelsHidden()
        // Keep the label on one line in the crowded toolbar row; the flexible search
        // field gives way instead of truncating the menu to "Jurisdic…" (ACTION-2).
        .fixedSize()
        .accessibilityLabel(title)
    }

    private func brokerDetailSheet(_ broker: Broker) -> some View {
        NavigationStack {
            Form {
                Section {
                    VStack(alignment: .leading, spacing: SymairaSpacing.xSmall) {
                        Text(broker.name)
                            .symairaText(.heading)
                        if let website = broker.website {
                            Link(website, destination: URL(string: website) ?? URL(string: "about:blank")!)
                                .symairaText(.caption)
                        }
                    }
                }

                Section {
                    detailRow(L("ID"), broker.brokerId)
                    detailRow(L("Category"), broker.category ?? "—")
                    detailRow(L("Priority"), broker.priority ?? "—")
                    detailRow(L("Jurisdictions"), broker.jurisdictions?.joined(separator: ", ") ?? "—")
                    detailRow(L("Laws"), broker.laws?.joined(separator: ", ") ?? "—")
                    if let sensitivity = broker.dataSensitivity {
                        detailRow(L("Data Sensitivity"), "\(sensitivity)/5")
                    }
                    if let disabled = broker.disabled, disabled {
                        detailRow(L("Status"), L("DISABLED"))
                    }
                }

                // Opt-out channels
                if let optOut = broker.optOut, !optOut.isEmpty {
                    Section(L("Opt-Out Channels")) {
                        ForEach(optOut.indices, id: \.self) { index in
                            let channel = optOut[index]
                            VStack(alignment: .leading, spacing: SymairaSpacing.xSmall) {
                                HStack {
                                    StatusBadge(status: channel.type)
                                    if let endpoint = channel.endpoint {
                                        Text(endpoint)
                                            .symairaText(.caption)
                                    }
                                    if let url = channel.url {
                                        Link(url, destination: URL(string: url) ?? URL(string: "about:blank")!)
                                            .symairaText(.caption)
                                    }
                                }
                                if let fields = channel.requiredFields, !fields.isEmpty {
                                    Text(String(format: L("Required fields: %@"), fields.joined(separator: ", ")))
                                        .symairaText(.caption)
                                }
                            }
                        }
                    }
                }

                if let notes = broker.notes, !notes.isEmpty {
                    Section(L("Notes")) {
                        Text(notes)
                            .symairaText(.secondary)
                    }
                }
            }
            .formStyle(.grouped)
            .symairaControlTier(.workbench)
            .navigationTitle(L("Broker Details"))
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L("Close")) { vm.selectedBroker = nil }
                        .symairaButtonStyle(.secondary)
                        .symairaToolbarItem()
                        .accessibilityIdentifier("symaira.sheet.dismiss")
                }
            }
        }
        .frame(width: 520, height: 600)
    }

    private func detailRow(_ label: String, _ value: String) -> some View {
        LabeledContent(label) {
            Text(value)
                .symairaText(.callout)
                .textSelection(.enabled)
        }
    }
}

/// Its own type, so a test can lay it out at the default window size.
struct BrokersTable: View {
    let brokers: [Broker]
    @Binding var selection: Broker.ID?
    @Binding var sortOrder: [KeyPathComparator<Broker>]
    let open: (Broker) -> Void

    var body: some View {
        Table(brokers.sorted(using: sortOrder), selection: $selection, sortOrder: $sortOrder) {
            TableColumn(L("Name"), value: \.name) { broker in
                Text(broker.name)
            }
            .width(min: 140, ideal: 210)
            TableColumn(L("Category"), value: \.categorySortKey) { broker in
                Text(broker.categoryDisplay)
            }
            .width(min: 90, ideal: 130)
            // Sorted by severity, not alphabetically.
            TableColumn(L("Priority"), value: \.priorityRank) { broker in
                if let priority = broker.priority {
                    SymairaBadge(
                        priority.capitalized,
                        tone: priority == "high" ? .critical : .warning)
                } else {
                    Text("—").foregroundStyle(BrandColors.textMuted)
                }
            }
            .width(min: 70, ideal: 84)
            TableColumn(L("Jurisdictions"), value: \.jurisdictionsSortKey) { broker in
                Text(broker.jurisdictionSummary)
            }
            .width(min: 90, ideal: 130)
            TableColumn(L("Channels"), value: \.channelsSortKey) { broker in
                Text(broker.channelSummary)
            }
            .width(min: 90, ideal: 130)
        }
        .contextMenu(forSelectionType: Broker.ID.self) { ids in
            if let broker = broker(for: ids) {
                Button(L("Show Details")) { open(broker) }
            }
        } primaryAction: { ids in
            // Double-click opens the same detail sheet as before.
            if let broker = broker(for: ids) { open(broker) }
        }
        .onKeyPress(.return) {
            if let broker = broker(for: selection.map { [$0] } ?? []) {
                open(broker)
                return .handled
            }
            return .ignored
        }
        .frame(maxHeight: .infinity)
        .symairaCard()
    }

    private func broker(for ids: Set<Broker.ID>) -> Broker? {
        guard let id = ids.first else { return nil }
        return brokers.first { $0.brokerId == id }
    }
}
