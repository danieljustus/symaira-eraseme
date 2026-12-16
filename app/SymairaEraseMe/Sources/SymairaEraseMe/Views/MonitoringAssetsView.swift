import SwiftUI
import SymairaTheme

/// Monitored assets sheet (#1457): add and remove email addresses, choose the
/// primary address, switch monitoring per asset and read the per-asset status.
/// Presenting it as a native sheet keeps the sidebar at its destination count
/// while every write round-trips through `monitor_assets_update`.
struct MonitoringAssetsView: View {
    @StateObject private var vm = MonitoringAssetsViewModel()
    @Environment(\.dismiss) private var dismiss
    @State private var newAddress = ""
    @State private var pendingRemoval: MonitoredAsset?

    var body: some View {
        NavigationStack {
            Form {
                if let notice = vm.actionNotice {
                    Section {
                        SymairaNotice(message: notice, tone: .positive)
                    }
                }
                if let error = vm.actionError {
                    Section {
                        SymairaNotice(message: error, tone: .critical)
                    }
                }
                switch vm.state {
                case .idle, .loading:
                    Section {
                        ProgressView(L("Loading monitored assets…"))
                    }
                case .failed(let message):
                    Section {
                        SymairaNotice(message: message, tone: .critical)
                        Button(L("Retry")) { Task { await vm.refresh() } }
                            .symairaButtonStyle(.secondary)
                    }
                case .loaded:
                    addSection
                    assetsSection
                    if let monitoring = vm.monitoring {
                        Section(L("Summary")) {
                            LabeledContent(L("Unresolved Alerts")) {
                                Text(monitoring.unresolved.plainDigits)
                                    .monospacedDigit()
                            }
                            LabeledContent(L("Resolved Alerts")) {
                                Text(monitoring.resolved.plainDigits)
                                    .monospacedDigit()
                            }
                        }
                    }
                }
            }
            .formStyle(.grouped)
            .symairaControlTier(.workbench)
            .navigationTitle(L("Monitored Assets"))
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L("Close")) { dismiss() }
                        .symairaButtonStyle(.secondary)
                        .symairaToolbarItem()
                        .accessibilityIdentifier("symaira.sheet.dismiss")
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(L("Done")) { dismiss() }
                        .symairaButtonStyle(.primary)
                        .symairaToolbarItem()
                        .accessibilityIdentifier("symaira.sheet.primary")
                }
            }
        }
        .frame(width: 620, height: 620)
        .task { await vm.refresh() }
        .confirmationDialog(
            L("Stop Monitoring This Address?"),
            isPresented: Binding(
                get: { pendingRemoval != nil },
                set: { if !$0 { pendingRemoval = nil } }
            ),
            titleVisibility: .visible,
            presenting: pendingRemoval
        ) { asset in
            Button(L("Remove Address"), role: .destructive) {
                Task {
                    await vm.remove(asset)
                    pendingRemoval = nil
                }
            }
            Button(L("Cancel"), role: .cancel) { pendingRemoval = nil }
        } message: { asset in
            Text(String(format: L("Stop monitoring %@? The identity profile is unchanged."), asset.value))
        }
    }

    // MARK: - Add

    private var addSection: some View {
        Section {
            TextField(
                L("Email Address"), text: $newAddress,
                prompt: Text(L("name@example.com"))
            )
            .accessibilityLabel(L("Email Address"))
            Button(L("Add Address")) {
                Task {
                    if await vm.add(value: newAddress) {
                        newAddress = ""
                    }
                }
            }
            .symairaButtonStyle(.secondary)
            .disabled(vm.isUpdating)
        } header: {
            Text(L("Add Email Address"))
        } footer: {
            Text(L("Adding an address starts breach checks only after monitoring is switched on in Settings."))
        }
    }

    // MARK: - Assets

    private var assetsSection: some View {
        Section {
            if vm.isEmpty {
                Text(L("No monitored assets yet."))
                    .symairaText(.caption)
            } else {
                ForEach(vm.assets) { asset in
                    assetRow(asset)
                }
            }
        } header: {
            Text(L("Monitored Assets"))
        } footer: {
            Text(L("Profile-sourced addresses come from your identity profile. Removing one here stops monitoring only and leaves the profile unchanged."))
        }
    }

    private func assetRow(_ asset: MonitoredAsset) -> some View {
        VStack(alignment: .leading, spacing: SymairaSpacing.small) {
            Toggle(isOn: Binding(
                get: { asset.isEnabled },
                set: { enabled in Task { await vm.setEnabled(enabled, for: asset) } }
            )) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(asset.value)
                        .symairaText(.callout)
                    HStack(spacing: SymairaSpacing.xSmall) {
                        Text(asset.isProfileSourced ? L("Profile") : L("User"))
                            .symairaText(.caption)
                        if asset.isPrimary {
                            Text("·").accessibilityHidden(true)
                            Text(L("Primary"))
                                .symairaText(.caption)
                        }
                    }
                }
            }
            .toggleStyle(.switch)
            .tint(SymairaTokens.selected)
            .accessibilityLabel(String(format: L("Monitor %@"), asset.value))

            HStack(spacing: SymairaSpacing.small) {
                Text(statusText(asset))
                    .symairaText(.caption)
                if let lastChecked = asset.lastCheckedDate {
                    Text("·").accessibilityHidden(true)
                    Text(String(format: L("Checked %@"), lastChecked.formatted(.dateTime.year().month().day().hour().minute())))
                        .symairaText(.caption)
                }
                Spacer()
                if !asset.isPrimary {
                    Button(L("Set Primary")) {
                        Task { await vm.setPrimary(asset) }
                    }
                    .symairaButtonStyle(.secondary)
                    .disabled(vm.isUpdating)
                }
                Button(L("Remove"), role: .destructive) {
                    pendingRemoval = asset
                }
                .symairaButtonStyle(.destructive)
                .disabled(vm.isUpdating)
            }
        }
        .contextMenu {
            if !asset.isPrimary {
                Button(L("Set Primary")) { Task { await vm.setPrimary(asset) } }
            }
            Button(L("Remove"), role: .destructive) { pendingRemoval = asset }
        }
    }

    private func statusText(_ asset: MonitoredAsset) -> String {
        guard asset.isEnabled else { return L("Monitoring off") }
        if asset.unresolved == 0 { return L("No alerts") }
        return String(format: asset.unresolved == 1 ? L("%d alert") : L("%d alerts"), asset.unresolved)
    }
}
