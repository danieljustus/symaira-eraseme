import SwiftUI
import SymairaTheme

/// Settings view — server management, connection, and configuration.
struct SettingsView: View {
    @EnvironmentObject var serverManager: ServerManager
    @StateObject private var vm: SettingsViewModel
    @AppStorage("symeraseme_appearance") private var appearance: SymairaAppearance = .system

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
                appearanceSection
                serverSection
                connectionSection
                configurationSection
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
            Text("Settings")
                .symairaText(.display)
            Text("Configure the MCP server connection and app preferences")
                .symairaText(.caption)
        }
    }

    // MARK: - Appearance Section

    private var appearanceSection: some View {
        Section("Appearance") {
            LabeledContent("Color scheme") {
                SymairaAppearancePicker(selection: $appearance)
                    .frame(width: 300)
            }
        }
    }

    // MARK: - Server Section

    private var serverSection: some View {
        Section("MCP Server") {
            HStack(spacing: SymairaSpacing.large) {
                HStack(spacing: SymairaSpacing.medium) {
                    SymairaStatusLabel(
                        serverManager.isRunning ? "Running" : "Stopped",
                        tone: serverManager.isRunning ? .positive : .critical
                    )
                    if let pid = serverManager.pid {
                        Text("PID \(String(pid))")
                            .symairaText(.monoSmall)
                    }
                }

                Spacer(minLength: SymairaSpacing.medium)

                if serverManager.isRunning {
                    Button("Stop Server") {
                        serverManager.stop()
                    }
                    .symairaButtonStyle(.secondary)
                } else {
                    Button("Start Server") {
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
        Section("Connection") {
            TextField("Host", text: $serverManager.host)
                .accessibilityLabel("Host")
                .onChange(of: serverManager.host) { _, _ in
                    MCPClient.configuredHost = serverManager.host
                }

            TextField("Port", value: $serverManager.port, format: .number.grouping(.never))
                .accessibilityLabel("Port")
                .onChange(of: serverManager.port) { _, _ in
                    MCPClient.configuredPort = serverManager.port
                }

            Button("Test Connection") {
                Task { await vm.checkConnection() }
            }
            .symairaButtonStyle(.secondary)
            .disabled(vm.isChecking)

            HStack(spacing: SymairaSpacing.medium) {
                SymairaStatusLabel(
                    vm.isConnected ? "Connected" : "Not connected",
                    tone: vm.isConnected ? .positive : .critical
                )
                if vm.isChecking {
                    ProgressView()
                        .controlSize(.mini)
                        .accessibilityLabel("Checking connection")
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
        Section("Configuration") {
            // The placeholder is not the field's name; the row label names it (#1317).
            TextField("Binary Path", text: $serverManager.binaryPath, prompt: Text("Auto-detect"))
                .accessibilityLabel("Binary Path")

            TextField(
                "Data Directory", text: $serverManager.dataDir,
                prompt: Text("Default (\(ServerManager.defaultDataDir))")
            )
            .accessibilityLabel("Data Directory")

            SecureField("API Key", text: $serverManager.anthropicKey, prompt: Text("ANTHROPIC_API_KEY"))
                .accessibilityLabel("API Key")

            if let error = serverManager.apiKeyStorageError {
                SymairaNotice(message: error, tone: .critical) { serverManager.apiKeyStorageError = nil }
            }
        }
    }

    // MARK: - About

    private var aboutSection: some View {
        Section("About") {
            HStack {
                Text("Symaira EraseMe")
                    .symairaText(.callout)
                Text("•")
                    .foregroundStyle(BrandColors.textMuted)
                    .accessibilityHidden(true)
                Text("Native Dashboard")
                    .symairaText(.secondary)
            }

            Text("Connects to the Symaira MCP server for GDPR/CCPA data broker removal automation.")
                .symairaText(.caption)
        }
    }
}
