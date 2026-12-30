import SwiftUI
import SymairaTheme
import SymairaUpdateCheck

/// Settings view — server management, connection, and configuration.
struct SettingsView: View {
    @EnvironmentObject var serverManager: ServerManager
    @StateObject private var vm: SettingsViewModel
    @StateObject private var monitoring = MonitoringSettingsViewModel()
    @AppStorage("symeraseme_appearance") private var appearance: SymairaAppearance = .system
    @ObservedObject private var updates = AppUpdateModel.shared
    @State private var showingAssets = false
    @State private var confirmEnableMonitoring = false

    init(serverManager: ServerManager) {
        _vm = StateObject(wrappedValue: SettingsViewModel(serverManager: serverManager))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            header
                .padding(.horizontal, SymairaSpacing.xLarge)
                .padding(.top, SymairaSpacing.xLarge)
                .frame(maxWidth: .infinity, alignment: .leading)
            // Native grouped form (UI catalog E17): it scrolls itself, so the
            // settings window adds no second scroll view (LAYOUT-5).
            Form {
                IdentitySection(identity: serverManager.identity)
                MailAccountSection(mail: serverManager.mailAccount)
                appearanceSection
                monitoringSection
                serverSection
                connectionSection
                configurationSection
                updatesSection
                aboutSection
            }
            .formStyle(.grouped)
            .symairaControlTier(.workbench)
        }
        .frame(maxWidth: 768)
        .frame(maxWidth: .infinity)
        .background(SymairaTokens.canvas)
        .onAppear { appearance.apply() }
        .onChange(of: appearance) { _, value in value.apply() }
        .task { await vm.checkConnection() }
        .task { await monitoring.refresh() }
        .onChange(of: serverManager.mcpReachable) { _, reachable in
            if reachable { Task { await monitoring.refresh() } }
        }
        .onChange(of: showingAssets) { _, shown in
            if !shown { Task { await monitoring.refresh() } }
        }
        .sheet(isPresented: $showingAssets) {
            MonitoringAssetsView()
        }
        .confirmationDialog(
            L("Enable Breach Monitoring?"),
            isPresented: $confirmEnableMonitoring,
            titleVisibility: .visible
        ) {
            Button(L("Enable Monitoring")) {
                Task { await monitoring.setEnabled(true) }
            }
            Button(L("Cancel"), role: .cancel) {}
        } message: {
            Text(L("Enabling monitoring sends each monitored email address in full to XposedOrNot for a breach check, and to Have I Been Pwned (HIBP) if it is configured separately in the CLI."))
        }
        .onChange(of: serverManager.isRunning) { _, running in
            guard running else { return }
            Task {
                // The server needs a moment to accept connections. Retry
                // briefly so the Connection section reflects the running
                // server without pressing Test Connection or waiting for
                // the next shared poll.
                for _ in 0..<6 {
                    await vm.checkConnection()
                    if vm.isConnected { break }
                    try? await Task.sleep(for: .seconds(2))
                }
            }
        }
    }

    private var header: some View {
        VStack(alignment: .leading) {
            Text(L("Settings"))
                .symairaText(.display)
            Text(L("Configure the MCP server connection and app preferences"))
                .symairaText(.caption)
        }
    }

    // MARK: - Breach Monitoring Section

    private var monitoringSection: some View {
        Section {
            if let notice = monitoring.actionNotice {
                SymairaNotice(message: notice, tone: .positive)
            }
            if let error = monitoring.actionError {
                SymairaNotice(message: error, tone: .critical)
            }
            switch monitoring.state {
            case .idle, .loading:
                ProgressView(L("Loading monitoring settings…"))
            case .failed(let message):
                SymairaNotice(message: message, tone: .critical)
                Button(L("Retry")) { Task { await monitoring.refresh() } }
                    .symairaButtonStyle(.secondary)
            case .loaded(_):
                if let settings = monitoring.settings {
                    Toggle(isOn: Binding(
                        get: { settings.enabled },
                        set: { enabled in
                            if enabled {
                                confirmEnableMonitoring = true
                            } else {
                                Task { await monitoring.setEnabled(false) }
                            }
                        }
                    )) {
                        Text(L("Enable Breach Monitoring"))
                    }
                    .toggleStyle(.switch)
                    .tint(SymairaTokens.selected)
                    .disabled(monitoring.isUpdating)

                    Toggle(isOn: Binding(
                        get: { settings.emailNotifications },
                        set: { value in Task { await monitoring.setEmailNotifications(value) } }
                    )) {
                        Text(L("Email Notifications"))
                    }
                    .toggleStyle(.switch)
                    .tint(SymairaTokens.selected)
                    .disabled(monitoring.isUpdating)

                    Toggle(isOn: Binding(
                        get: { settings.macNotifications },
                        set: { value in Task { await monitoring.setMacNotifications(value) } }
                    )) {
                        Text(L("macOS Notifications"))
                    }
                    .toggleStyle(.switch)
                    .tint(SymairaTokens.selected)
                    .disabled(monitoring.isUpdating)

                    Toggle(isOn: Binding(
                        get: { settings.monthly },
                        set: { value in Task { await monitoring.setMonthly(value) } }
                    )) {
                        Text(L("Monthly Re-check"))
                    }
                    .toggleStyle(.switch)
                    .tint(SymairaTokens.selected)
                    .disabled(monitoring.isUpdating)

                    Button(L("Manage Assets")) { showingAssets = true }
                        .symairaButtonStyle(.secondary)
                        .disabled(monitoring.isUpdating)

                    if let summary = monitoring.monitoring {
                        LabeledContent(L("Unresolved Alerts")) {
                            Text(summary.unresolved.plainDigits).monospacedDigit()
                        }
                        if summary.byKind.total > 0 {
                            LabeledContent(L("Monitored Assets")) {
                                Text(summary.byKind.total.plainDigits).monospacedDigit()
                            }
                        }
                    }
                }
            }
        } header: {
            Text(L("Breach Monitoring"))
        } footer: {
            Text(L("macOS asks for notification permission only after you turn on macOS notifications. Alerts are checked while the app runs."))
        }
    }

    private var appearanceSection: some View {
        Section(L("Appearance")) {
            LabeledContent(L("Color scheme")) {
                SymairaAppearancePicker(selection: $appearance)
                    .frame(width: 300)
            }
        }
    }

    // MARK: - Server Section

    private var serverSection: some View {
        Section(L("MCP Server")) {
            HStack(spacing: SymairaSpacing.large) {
                HStack(spacing: SymairaSpacing.medium) {
                    SymairaStatusLabel(
                        serverManager.isRunning ? L("Running") : L("Stopped"),
                        tone: serverManager.isRunning ? .positive : .critical
                    )
                    if let pid = serverManager.pid {
                        Text(String(format: L("PID %@"), String(pid)))
                            .symairaText(.monoSmall)
                    }
                }

                Spacer(minLength: SymairaSpacing.medium)

                if serverManager.isRunning {
                    Button(L("Stop Server")) {
                        serverManager.stop()
                    }
                    .symairaButtonStyle(.secondary)
                } else {
                    Button(L("Start Server")) {
                        serverManager.start()
                    }
                    .symairaButtonStyle(.primary)
                }
            }

            if let error = serverManager.lastError {
                SymairaNotice(message: error, tone: .critical) { serverManager.lastError = nil }
            }
        }
    }

    // MARK: - Connection Section

    private var connectionSection: some View {
        Section(L("Connection")) {
            TextField(L("Host"), text: $serverManager.host)
                .accessibilityLabel(L("Host"))
                .onChange(of: serverManager.host) { _, _ in
                    MCPClient.configuredHost = serverManager.host
                }

            TextField(L("Port"), value: $serverManager.port, format: .number.grouping(.never))
                .accessibilityLabel(L("Port"))
                .onChange(of: serverManager.port) { _, _ in
                    MCPClient.configuredPort = serverManager.port
                }

            Button(L("Test Connection")) {
                Task { await vm.checkConnection() }
            }
            .symairaButtonStyle(.secondary)
            .disabled(vm.isChecking)

            HStack(spacing: SymairaSpacing.medium) {
                SymairaStatusLabel(
                    vm.isConnected ? L("Connected") : L("Not connected"),
                    tone: vm.isConnected ? .positive : .critical
                )
                if vm.isChecking {
                    ProgressView()
                        .controlSize(.mini)
                        .accessibilityLabel(L("Checking connection"))
                }
            }

            if let error = vm.lastCheckError {
                Text(error)
                    .symairaText(.caption, respectsForeground: false)
                    .foregroundStyle(BrandColors.rejected)
            }
        }
    }

    // MARK: - Configuration Section

    private var configurationSection: some View {
        Section(L("Configuration")) {
            // The placeholder is not the field's name; the row label names it (#1317).
            TextField(L("Binary Path"), text: $serverManager.binaryPath, prompt: Text(L("Auto-detect")))
                .accessibilityLabel(L("Binary Path"))

            TextField(
                L("Data Directory"), text: $serverManager.dataDir,
                prompt: Text(String(format: L("Default (%@)"), ServerManager.defaultDataDir))
            )
            .accessibilityLabel(L("Data Directory"))

            SecureField(L("API Key"), text: $serverManager.anthropicKey, prompt: Text(L("ANTHROPIC_API_KEY")))
                .accessibilityLabel(L("API Key"))

            if let error = serverManager.apiKeyStorageError {
                SymairaNotice(message: error, tone: .critical) { serverManager.apiKeyStorageError = nil }
            }
        }
    }

    // MARK: - Updates

    private var updatesSection: some View {
        Section(L("Updates")) {
            LabeledContent(L("Version")) {
                Text(updates.currentVersion ?? L("Development build"))
                    .symairaText(.monoSmall)
            }

            Toggle(
                L("Check on Launch"),
                isOn: Binding(get: { updates.autoCheckEnabled }, set: { updates.autoCheckEnabled = $0 })
            )
            .disabled(updates.currentVersion == nil)

            HStack(spacing: SymairaSpacing.medium) {
                Text(updateStatusText)
                    .symairaText(.secondary)
                if updates.isChecking || updates.isInstalling {
                    ProgressView()
                        .controlSize(.mini)
                        .accessibilityLabel(updates.isInstalling ? L("Installing update") : L("Checking for updates"))
                }
                Spacer(minLength: SymairaSpacing.medium)
                Button(L("Check Now")) {
                    Task { await updates.checkForUpdates() }
                }
                .symairaButtonStyle(.secondary)
                .disabled(updates.currentVersion == nil || updates.isChecking || updates.isInstalling)
            }

            if case .available(let release) = updates.status {
                HStack(spacing: SymairaSpacing.medium) {
                    if updates.selfUpdateSupported {
                        Button(L("Install and Relaunch")) {
                            Task { await updates.install(release) }
                        }
                        .symairaButtonStyle(.primary)
                        .disabled(updates.isInstalling)
                    }
                    Button(L("Skip This Version")) { updates.skip(release) }
                        .symairaButtonStyle(.secondary)
                        .disabled(updates.isInstalling)
                    if let url = URL(string: release.htmlURL) {
                        Link(L("Release Notes"), destination: url)
                    }
                }
                if !updates.selfUpdateSupported {
                    Text(updates.selfUpdateBlockedNote)
                        .symairaText(.caption)
                }
            }

            if let error = updates.installError {
                SymairaNotice(message: error, tone: .critical) { updates.dismissInstallError() }
            }
        }
    }

    private var updateStatusText: String {
        guard updates.currentVersion != nil else { return L("Update checks are off in development builds.") }
        if updates.isInstalling { return L("Downloading and verifying the update…") }
        switch updates.status {
        case .unknown: return L("Not checked yet.")
        case .upToDate: return L("You have the latest version.")
        case .available(let release): return String(format: L("Version %@ is available."), release.tagName)
        case .skipped(let release): return String(format: L("Version %@ is skipped."), release.tagName)
        case .installing: return L("Downloading and verifying the update…")
        case .readyToRelaunch: return L("The update is installed.")
        case .error(let message): return String(format: L("The update check failed: %@"), message)
        }
    }

    // MARK: - About

    private var aboutSection: some View {
        Section(L("About")) {
            HStack {
                Text(L("Symaira EraseMe"))
                    .symairaText(.callout)
                Text("•")
                    .foregroundStyle(BrandColors.textMuted)
                    .accessibilityHidden(true)
                Text(L("Native Dashboard"))
                    .symairaText(.secondary)
            }

            Text(L("Connects to the Symaira MCP server for GDPR/CCPA data broker removal automation."))
                .symairaText(.caption)
        }
    }
}
