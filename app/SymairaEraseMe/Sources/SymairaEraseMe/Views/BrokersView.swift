import SwiftUI
import SymairaTheme

/// Brokers view — browse and filter the broker registry.
struct BrokersView: View {
    @StateObject private var vm = BrokersViewModel()

    var body: some View {
        SymairaPage(title: "Brokers", subtitle: vm.subtitle) {
            filterFields
            Spacer(minLength: 0)
            PageRefreshButton(title: "Brokers", refresh: vm.refresh)
        } content: {
            SymairaPageState(state: vm.state.pageState, loading: "Loading brokers…", retry: { Task { await vm.refresh() } }) { _ in
                if vm.filteredBrokers.isEmpty {
                    SymairaPageEmpty(
                        icon: .team,
                        title: "No Brokers Found",
                        message: "Adjust filters or check the broker registry."
                    )
                } else {
                    brokerGrid
                }
            }
        }
        // Filters apply on change, like every other page; no separate Apply step.
        .task(id: "\(vm.filterJurisdiction)|\(vm.filterPriority)|\(vm.filterCategory)") { await vm.refresh() }
        .sheet(item: $vm.selectedBroker) { broker in
            brokerDetailSheet(broker)
        }
    }

    /// One row that always fits the minimum window: each native menu picker carries its
    /// own name as the label, so the toolbar zone never wraps.
    private var filterFields: some View {
        HStack(spacing: SymairaSpacing.medium) {
            TextField("Search…", text: $vm.searchText)
                .textFieldStyle(.symaira)
            // Options come from the registry: a fixed list offered law names as
            // jurisdictions and missed the "other" category (#1313).
            filterMenu(
                "Jurisdiction", selection: $vm.filterJurisdiction,
                options: RegistryFacets.options(vm.facets.jurisdictions, all: "Jurisdiction"))
            filterMenu(
                "Category", selection: $vm.filterCategory,
                options: RegistryFacets.options(vm.facets.categories, all: "Category"))
            filterMenu(
                "Priority", selection: $vm.filterPriority,
                options: RegistryFacets.options(vm.facets.priorities, all: "Priority"))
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

    private var brokerGrid: some View {
        let columns = [
            GridItem(.adaptive(minimum: 220, maximum: 320), spacing: SymairaSpacing.medium)
        ]

        return LazyVGrid(columns: columns, spacing: SymairaSpacing.medium) {
            ForEach(vm.filteredBrokers) { broker in
                Button {
                    vm.selectedBroker = broker
                } label: {
                    BrokerCard(broker: broker)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Details for \(broker.name)")
            }
        }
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
                    detailRow("ID", broker.brokerId)
                    detailRow("Category", broker.category ?? "—")
                    detailRow("Priority", broker.priority ?? "—")
                    detailRow("Jurisdictions", broker.jurisdictions?.joined(separator: ", ") ?? "—")
                    detailRow("Laws", broker.laws?.joined(separator: ", ") ?? "—")
                    if let sensitivity = broker.dataSensitivity {
                        detailRow("Data Sensitivity", "\(sensitivity)/5")
                    }
                    if let disabled = broker.disabled, disabled {
                        detailRow("Status", "DISABLED")
                    }
                }

                // Opt-out channels
                if let optOut = broker.optOut, !optOut.isEmpty {
                    Section("Opt-Out Channels") {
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
                                    Text("Required fields: \(fields.joined(separator: ", "))")
                                        .symairaText(.caption)
                                }
                            }
                        }
                    }
                }

                if let notes = broker.notes, !notes.isEmpty {
                    Section("Notes") {
                        Text(notes)
                            .symairaText(.secondary)
                    }
                }
            }
            .formStyle(.grouped)
            .symairaControlTier(.workbench)
            .navigationTitle("Broker Details")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Close") { vm.selectedBroker = nil }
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

struct BrokerCard: View {
    let broker: Broker

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(broker.name)
                    .symairaText(.bodyEmphasized)
                    .lineLimit(1)
                Spacer()
                if let priority = broker.priority {
                    SymairaBadge(priority.capitalized, tone: priority == "high" ? .critical : .warning)
                }
            }

            if let category = broker.category {
                Text(category.replacingOccurrences(of: "-", with: " ").capitalized)
                    .symairaText(.caption, respectsForeground: false)
                    .foregroundStyle(BrandColors.textSecondary)
            }

            if let jurisdictions = broker.jurisdictions, !jurisdictions.isEmpty {
                HStack(spacing: 4) {
                    ForEach(jurisdictions, id: \.self) { jur in
                        SymairaBadge(jur)
                    }
                }
            }

            if let channels = broker.optOut {
                HStack(spacing: SymairaSpacing.small) {
                    ForEach(channels, id: \.type) { ch in
                        Label(ch.type, symairaIcon: ch.type == "email" ? .mail : .link, size: 12)
                            .symairaText(.caption)
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .symairaCard(padding: SymairaSpacing.medium)
        .contentShape(Rectangle())
    }
}
