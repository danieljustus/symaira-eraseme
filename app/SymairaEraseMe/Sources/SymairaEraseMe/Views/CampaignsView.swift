import SwiftUI
import SymairaTheme

/// Campaigns management view — list, create, and execute campaigns.
struct CampaignsView: View {
    @EnvironmentObject private var serverManager: ServerManager
    @StateObject private var vm = CampaignsViewModel()
    @ObservedObject private var commands = AppCommandCenter.shared
    @State private var selection: DashboardCampaign.ID?
    @State private var showExecuteAlert = false
    @State private var showIdentitySheet = false
    @State private var showMailSheet = false
    @State private var pendingExecuteId: String?

    var body: some View {
        SymairaPage(
            title: L("Campaigns"), subtitle: L("Removal campaigns and their progress"),
            maxWidth: PageLayout.maxWidth
        ) {
            Spacer()
            Button {
                commands.showsNewCampaign = true
            } label: {
                Label(L("New Campaign"), symairaIcon: .add)
            }
            .symairaButtonStyle(.primary)
            PageRefreshButton(title: L("Campaigns"), refresh: vm.refresh)
        } content: {
            if let plan = vm.planResult {
                SymairaNotice(message: plan.summary, tone: .positive)
            }
            if let outcome = vm.executeResult {
                SymairaNotice(title: outcome.title, message: outcome.message, tone: outcome.tone) {
                    vm.executeResult = nil
                }
            }
            SymairaPageState(
                state: vm.state.pageState, loading: vm.isExecuting ? L("Sending requests…") : L("Loading campaigns…"),
                retry: { Task { await vm.refresh() } }
            ) { campaigns in
                if campaigns.isEmpty {
                    SymairaPageEmpty(
                        icon: .announcement,
                        title: L("No Campaigns"),
                        message: L("Create your first campaign to start removing data from brokers.")
                    )
                } else {
                    CampaignsTable(campaigns: campaigns, selection: $selection) { id in
                        Task { await prepareExecution(id) }
                    }
                }
            }
        }
        .task { await vm.refresh() }
        .onChange(of: commands.refreshToken) { _, _ in
            Task { await vm.refresh() }
        }
        .sheet(isPresented: $commands.showsNewCampaign) {
            createSheet
        }
        // Without a name no broker can find the user, and every request fails.
        .sheet(isPresented: $showIdentitySheet) {
            if case .ready = serverManager.identity.state { Task { await askToExecute() } }
        } content: {
            IdentitySheet(identity: serverManager.identity)
        }
        // Without an account every email request fails.
        .sheet(isPresented: $showMailSheet) {
            if serverManager.mailAccount.account != nil {
                showExecuteAlert = true
            } else {
                pendingExecuteId = nil
            }
        } content: {
            MailAccountSheet(mail: serverManager.mailAccount)
        }
        .alert(L("Execute Campaign?"), isPresented: $showExecuteAlert) {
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
            if let campaign = vm.campaigns.first(where: { $0.id == pendingExecuteId }) {
                Text(String(
                    format: L("Up to %d of %d planned requests in \"%@\" go out by email. A broker with a web form becomes a manual task. A sent request cannot be taken back."),
                    min(campaign.planned, CampaignExecutionSource.batchSize), campaign.planned, campaign.id))
            }
        }
    }

    private func prepareExecution(_ id: DashboardCampaign.ID) async {
        pendingExecuteId = id
        await serverManager.identity.load()
        if serverManager.identity.state == .missing {
            showIdentitySheet = true
        } else {
            await askToExecute()
        }
    }

    private func askToExecute() async {
        if serverManager.pid != nil { await serverManager.mailAccount.load() }
        if MailAccountStore.blocksExecution(serverPID: serverManager.pid, state: serverManager.mailAccount.state) {
            showMailSheet = true
        } else {
            showExecuteAlert = true
        }
    }

    private var createSheet: some View {
        NavigationStack {
            Form {
                Section(L("Campaign Details")) {
                    TextField(L("Campaign ID"), text: $vm.newCampaignId, prompt: Text(L("e.g. q4-gdpr")))
                    // Menus offer only registry values; free text matched exactly and
                    // silently planned nothing for "eu" or "Germany" (#1318).
                    filterRow(L("Jurisdiction"), selection: $vm.newCampaignJurisdiction, values: vm.facets.jurisdictions)
                    filterRow(L("Law"), selection: $vm.newCampaignLaw, values: vm.facets.laws)
                    filterRow(L("Priority"), selection: $vm.newCampaignPriority, values: vm.facets.priorities)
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
                        commands.showsNewCampaign = false
                        vm.resetForm()
                    }
                    .symairaButtonStyle(.secondary)
                    .symairaToolbarItem()
                    .accessibilityIdentifier("symaira.sheet.dismiss")
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(L("Create Campaign")) {
                        Task {
                            if await vm.createCampaign() { commands.showsNewCampaign = false }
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
        let options = RegistryFacets.options(values, all: L("Any"))
        return Picker(label, selection: selection) {
            ForEach(options.indices, id: \.self) { index in
                Text(options[index].label).tag(options[index].value)
            }
        }
        .pickerStyle(.menu)
    }
}

/// Its own type, so a test can lay it out at the default window size.
struct CampaignsTable: View {
    let campaigns: [DashboardCampaign]
    @Binding var selection: DashboardCampaign.ID?
    /// Asks before it sends anything (ACTION-9, #1412).
    let execute: (DashboardCampaign.ID) -> Void

    var body: some View {
        // Wider columns than the card hide Execute behind a horizontal scroll
        // (#1364). Each cell adds about 17 pt padding. A figure per status took
        // ten columns; the attention column names those that are not zero.
        Table(campaigns, selection: $selection) {
            TableColumn(L("ID")) { Text($0.id).lineLimit(1) }
                .width(min: 60, ideal: 110)
            TableColumn(L("Total")) { Text("\($0.total.plainDigits)").monospacedDigit() }
                .width(min: 40, ideal: 54)
            TableColumn(L("Planned")) { Text("\($0.planned.plainDigits)").monospacedDigit() }
                .width(min: 50, ideal: 60)
            TableColumn(L("In Flight")) {
                Text("\($0.inProgress.plainDigits)").monospacedDigit()
            }
            .width(min: 56, ideal: 84)
            TableColumn(L("Confirmed")) { Text("\($0.confirmed.plainDigits)").foregroundStyle(BrandColors.confirmed).monospacedDigit() }
                .width(min: 62, ideal: 72)
            TableColumn(L("Needs Attention")) { CampaignAttention(campaign: $0) }
                .width(min: 160, ideal: 234)
            TableColumn(L("Actions")) { campaign in
                Button(L("Execute")) { execute(campaign.id) }
                    .symairaButtonStyle(.secondary)
                    .controlSize(.small)
                    .disabled(!canExecute(campaign.id))
            }
            .width(min: 72, ideal: 80)
        }
        .contextMenu(forSelectionType: DashboardCampaign.ID.self) { ids in
            if let id = ids.first {
                Button(L("Execute")) { execute(id) }
                    .disabled(!canExecute(id))
            }
        } primaryAction: { ids in
            if let id = ids.first, canExecute(id) { execute(id) }
        }
        .frame(minHeight: 200)
        .symairaCard()
    }

    private func canExecute(_ id: DashboardCampaign.ID) -> Bool {
        campaigns.contains { $0.id == id && $0.planned > 0 }
    }
}
