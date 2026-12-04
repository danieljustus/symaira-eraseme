import SwiftUI
import SymairaTheme

/// Campaigns management view — list, create, and execute campaigns.
struct CampaignsView: View {
    @StateObject private var vm = CampaignsViewModel()
    @ObservedObject private var commands = AppCommandCenter.shared
    @State private var selection: DashboardCampaign.ID?
    @State private var showCreateSheet = false
    @State private var showExecuteAlert = false
    @State private var pendingExecuteId: String?

    var body: some View {
        SymairaPage(title: L("Campaigns"), subtitle: L("Removal campaigns and their progress")) {
            Spacer()
            Button {
                showCreateSheet = true
            } label: {
                Label(L("New Campaign"), symairaIcon: .add)
            }
            .symairaButtonStyle(.primary)
            PageRefreshButton(title: L("Campaigns"), refresh: vm.refresh)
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
                        title: L("No Campaigns"),
                        message: L("Create your first campaign to start removing data from brokers.")
                    )
                } else {
                    campaignsTable(campaigns)
                }
            }
        }
        .task { await vm.refresh() }
        .onChange(of: commands.refreshToken) { _, _ in
            Task { await vm.refresh() }
        }
        .onChange(of: commands.newCampaignToken) { _, _ in
            showCreateSheet = true
        }
        .sheet(isPresented: $showCreateSheet) {
            createSheet
        }
        .alert("Execute Campaign", isPresented: $showExecuteAlert) {
            Button(L("Cancel"), role: .cancel) { pendingExecuteId = nil }
            Button(L("Execute")) {
                if let id = pendingExecuteId {
                    Task {
                        await vm.executeCampaign(id)
                        pendingExecuteId = nil
                    }
                }
            }
        } message: {
            if let id = pendingExecuteId {
                Text(String(format: L("This will send opt-out requests for campaign \"%@\". Are you sure you want to proceed?"), id))
            }
        }
    }

    private func campaignsTable(_ campaigns: [DashboardCampaign]) -> some View {
        VStack(alignment: .leading, spacing: SymairaSpacing.small) {
            // Explicit widths: with the default column width the seven columns
            // overflowed the card at the default window size and hid Execute
            // behind a horizontal scroll. Each cell adds about 17 pt padding.
            Table(campaigns, selection: $selection) {
                TableColumn(L("ID")) { Text($0.id).lineLimit(1) }
                    .width(min: 60, ideal: 92)
                TableColumn(L("Kind")) { Text($0.kind ?? "—") }
                    .width(min: 44, ideal: 52)
                TableColumn(L("Total")) { Text("\($0.total.plainDigits)").monospacedDigit() }
                    .width(min: 40, ideal: 46)
                TableColumn(L("Planned")) { Text("\($0.planned.plainDigits)").monospacedDigit() }
                    .width(min: 50, ideal: 58)
                TableColumn(L("In Flight")) {
                    Text("\($0.inProgress.plainDigits)").monospacedDigit()
                }
                .width(min: 56, ideal: 64)
                TableColumn(L("Confirmed")) { Text("\($0.confirmed.plainDigits)").foregroundStyle(BrandColors.confirmed).monospacedDigit() }
                    .width(min: 62, ideal: 68)
                TableColumn(L("Rejected")) { Text("\($0.rejected.plainDigits)").foregroundStyle(BrandColors.rejected).monospacedDigit() }
                    .width(min: 54, ideal: 60)
                TableColumn(L("Send Failed")) { Text("\($0.sendFailed.plainDigits)").foregroundStyle(BrandColors.rejected).monospacedDigit() }
                    .width(min: 70, ideal: 78)
                // Overdue is a deadline flag on open requests, never an
                // exclusive status column (#1408).
                TableColumn(L("Overdue Flag")) { Text("\($0.overdue.plainDigits)").foregroundStyle(BrandColors.overdue).monospacedDigit() }
                    .width(min: 74, ideal: 82)
                TableColumn(L("Actions")) { campaign in
                    Button(L("Execute")) {
                        pendingExecuteId = campaign.id
                        showExecuteAlert = true
                    }
                    .symairaButtonStyle(.secondary)
                    .controlSize(.small)
                }
                .width(min: 72, ideal: 80)
            }
            // Execute keeps its confirmation alert; the context menu only
            // opens the same path (POINTER-2, ACTION-9, #1412).
            .contextMenu(forSelectionType: DashboardCampaign.ID.self) { ids in
                if let id = ids.first {
                    Button(L("Execute")) {
                        pendingExecuteId = id
                        showExecuteAlert = true
                    }
                }
            } primaryAction: { ids in
                if let id = ids.first {
                    pendingExecuteId = id
                    showExecuteAlert = true
                }
            }
            .frame(minHeight: 200)
        }
        .symairaCard()
    }


    private var createSheet: some View {
        NavigationStack {
            Form {
                Section(L("Campaign Details")) {
                    TextField(L("Campaign ID"), text: $vm.newCampaignId, prompt: Text(L("e.g. q4-gdpr")))
                    // Menus offer only registry values; free text matched exactly and
                    // silently planned nothing for "eu" or "Germany" (#1318).
                    filterRow("Jurisdiction", selection: $vm.newCampaignJurisdiction, values: vm.facets.jurisdictions)
                    filterRow("Law", selection: $vm.newCampaignLaw, values: vm.facets.laws)
                    filterRow("Priority", selection: $vm.newCampaignPriority, values: vm.facets.priorities)
                    LabeledContent(L("Max Brokers")) {
                        Stepper(
                            "\(vm.newCampaignMaxBrokers.plainDigits)", value: $vm.newCampaignMaxBrokers, in: 1...500
                        )
                        .symairaText(.bodyEmphasized)
                        .accessibilityLabel(L("Max Brokers"))
                        .accessibilityValue(vm.newCampaignMaxBrokers.plainDigits)
                    }
                    LabeledContent(L("Matching Brokers")) {
                        Text(vm.matchCount.map(\.plainDigits) ?? "—")
                            .symairaText(.bodyEmphasized)
                    }
                    if vm.matchCount == 0 {
                        Text(L("No active broker matches these filters. Choose other filters to create a campaign."))
                            .symairaText(.caption, respectsForeground: false)
                            .foregroundStyle(BrandColors.rejected)
                    }
                }
            }
            .formStyle(.grouped)
            .symairaControlTier(.workbench)
            .navigationTitle(L("New Campaign"))
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L("Cancel")) {
                        showCreateSheet = false
                        vm.resetForm()
                    }
                    .symairaButtonStyle(.secondary)
                    .symairaToolbarItem()
                    .accessibilityIdentifier("symaira.sheet.dismiss")
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(L("Create Campaign")) {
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
