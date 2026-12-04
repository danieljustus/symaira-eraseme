import Foundation

/// View model for the Settings view.
@MainActor
final class SettingsViewModel: ObservableObject {
    /// Derived from `ServerManager.mcpReachable` — the single source of
    /// truth refreshed by the shared 10-second reachability poll — so the
    /// Settings "Test Connection" indicator and the sidebar footer can
    /// never contradict each other, including when the server stops.
    var isConnected: Bool { serverManager.mcpReachable }
    @Published var isChecking = false
    @Published var lastCheckError: String?

    let serverManager: ServerManager

    init(serverManager: ServerManager) {
        self.serverManager = serverManager
    }

    /// Check if the MCP server is reachable.
    /// Uses the shared reachability refresh so the Settings indicator and
    /// the sidebar footer always derive from the same poll.
    func checkConnection() async {
        isChecking = true
        lastCheckError = nil
        defer { isChecking = false }

        switch await serverManager.refreshReachability() {
        case .connected:
            break
        case .unauthorized:
            // One wording for the toolbar, the pages and Settings (#1402).
            lastCheckError = MCPClientError.unauthorized.errorDescription
        case .unreachable:
            lastCheckError = String(
                format: L("Server not reachable at %@:%d"),
                MCPClient.configuredHost, MCPClient.configuredPort)
        }
    }
}
