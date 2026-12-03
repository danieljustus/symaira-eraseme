import SwiftUI
import SymairaTheme

/// Campaigns management view — list, create, and execute campaigns.
struct CampaignsView: View {
    @StateObject private var vm = CampaignsViewModel()
    @State private var showCreateSheet = false
    @State private var showExecuteAlert = false
    @State private var pendingExecuteId: String?

    var body: some View {
        SymairaPage(title: "Campaigns", subtitle: "Removal campaigns and their progress") {
            Spacer()
            Button {
                showCreateSheet = true
            } label: {
                Label("New Campaign", symairaIcon: .add)
            }
            .symairaButtonStyle(.primary)
            PageRefreshButton(title: "Campaigns", refresh: vm.refresh)
        } content: {
            if let plan = vm.planResult {
                SymairaNotice(message: plan.summary, tone: .positive)
            }
            if let exec = vm.executeResult {
                SymairaNotice(message: exec.message ?? "Execution complete", tone: .positive)
            }
            SymairaPageState(state: vm.state.pageState, loading: "Loading campaigns…", retry: { Task { await vm.refresh() } }) { campaigns in
                if campaigns.isEmpty {
                    SymairaPageEmpty(
                        icon: .announcement,
                        title: "No Campaigns",
                        message: "Create your first campaign to start removing data from brokers."
                    )
                } else {
                    campaignsTable(campaigns)
                }
            }
        }
        .task { await vm.refresh() }
        .sheet(isPresented: $showCreateSheet) {
            createSheet
        }
        .alert("Execute Campaign", isPresented: $showExecuteAlert) {
            Button("Cancel", role: .cancel) { pendingExecuteId = nil }
            Button("Execute") {
                if let id = pendingExecuteId {
                    Task {
                        await vm.executeCampaign(id)
                        pendingExecuteId = nil
                    }
                }
            }
        } message: {
            if let id = pendingExecuteId {
                Text("This will send opt-out requests for campaign \"\(id)\". Are you sure you want to proceed?")
            }
        }
    }

    private func campaignsTable(_ campaigns: [DashboardCampaign]) -> some View {
        VStack(alignment: .leading, spacing: SymairaSpacing.small) {
            // Explicit widths: with the default column width the seven columns
            // overflowed the card at the default window size and hid Execute
            // behind a horizontal scroll. Each cell adds about 17 pt padding.
            Table(campaigns) {
                TableColumn("ID") { Text($0.id).lineLimit(1) }
                    .width(min: 70, ideal: 104)
                TableColumn("Kind") { Text($0.kind ?? "—") }
                    .width(min: 50, ideal: 56)
                TableColumn("Total") { Text("\($0.total.plainDigits)").monospacedDigit() }
                    .width(min: 44, ideal: 50)
                TableColumn("Confirmed") { Text("\($0.confirmed.plainDigits)").foregroundStyle(BrandColors.confirmed) }
                    .width(min: 64, ideal: 70)
                TableColumn("Rejected") { Text("\($0.rejected.plainDigits)").foregroundStyle(BrandColors.rejected) }
                    .width(min: 56, ideal: 60)
                TableColumn("Overdue") { Text("\($0.overdue.plainDigits)").foregroundStyle(BrandColors.overdue) }
                    .width(min: 56, ideal: 60)
                TableColumn("Actions") { campaign in
                    Button("Execute") {
                        pendingExecuteId = campaign.id
                        showExecuteAlert = true
                    }
                    .symairaButtonStyle(.secondary)
                    .controlSize(.small)
                }
                .width(min: 80, ideal: 80)
            }
            .frame(minHeight: 200)
        }
        .symairaCard()
    }


    private var createSheet: some View {
        NavigationStack {
            Form {
                Section("Campaign Details") {
                    TextField("Campaign ID", text: $vm.newCampaignId, prompt: Text("e.g. q4-gdpr"))
                    // Menus offer only registry values; free text matched exactly and
                    // silently planned nothing for "eu" or "Germany" (#1318).
                    filterRow("Jurisdiction", selection: $vm.newCampaignJurisdiction, values: vm.facets.jurisdictions)
                    filterRow("Law", selection: $vm.newCampaignLaw, values: vm.facets.laws)
                    filterRow("Priority", selection: $vm.newCampaignPriority, values: vm.facets.priorities)
                    LabeledContent("Max Brokers") {
                        Stepper(
                            "\(vm.newCampaignMaxBrokers.plainDigits)", value: $vm.newCampaignMaxBrokers, in: 1...500
                        )
                        .symairaText(.bodyEmphasized)
                        .accessibilityLabel("Max Brokers")
                        .accessibilityValue(vm.newCampaignMaxBrokers.plainDigits)
                    }
                    LabeledContent("Matching Brokers") {
                        Text(vm.matchCount.map(\.plainDigits) ?? "—")
                            .symairaText(.bodyEmphasized)
                    }
                    if vm.matchCount == 0 {
                        Text("No active broker matches these filters. Choose other filters to create a campaign.")
                            .symairaText(.caption, respectsForeground: false)
                            .foregroundStyle(BrandColors.rejected)
                    }
                }
            }
            .formStyle(.grouped)
            .symairaControlTier(.workbench)
            .navigationTitle("New Campaign")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") {
                        showCreateSheet = false
                        vm.resetForm()
                    }
                    .symairaButtonStyle(.secondary)
                    .symairaToolbarItem()
                    .accessibilityIdentifier("symaira.sheet.dismiss")
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Create Campaign") {
                        Task {
                            if await vm.createCampaign() { showCreateSheet = false }
                        }
                    }
                    .symairaButtonStyle(.primary)
                    .symairaToolbarItem()
                    .disabled(!vm.canCreateCampaign)
                    .accessibilityIdentifier("symaira.sheet.primary")
                }
            }
        }
        .frame(width: 520, height: 500)
        .task(id: "\(vm.newCampaignJurisdiction)|\(vm.newCampaignLaw)|\(vm.newCampaignPriority)") {
            await vm.refreshMatches()
        }
    }

    private func filterRow(_ label: String, selection: Binding<String>, values: [String]) -> some View {
        let options = RegistryFacets.options(values, all: "Any")
        return Picker(label, selection: selection) {
            ForEach(options.indices, id: \.self) { index in
                Text(options[index].label).tag(options[index].value)
            }
        }
        .pickerStyle(.menu)
    }


}
