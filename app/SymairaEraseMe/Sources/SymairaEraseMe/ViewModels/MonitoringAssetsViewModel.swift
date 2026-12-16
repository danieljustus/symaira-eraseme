import Foundation

/// Production sources for monitored assets and monitoring settings.
@MainActor
enum MonitoringSource {
    static func list() async throws -> MonitorAssetsResponse {
        try await MCPClient.shared.callTool("monitor_assets_list")
    }

    static func update(_ arguments: ToolArguments) async throws -> MonitorAssetsResponse {
        try await MCPClient.shared.callTool("monitor_assets_update", arguments: arguments)
    }
}

/// Explicit payloads for `monitor_assets_update`; every write carries
/// `confirm: true` because each one follows an explicit local user action.
enum MonitoringUpdateRequest {
    static func add(value: String, kind: String) -> ToolArguments {
        ["action": "add", "value": value, "kind": kind, "confirm": true]
    }

    static func remove(id: String) -> ToolArguments {
        // Only the monitoring entry is touched; the identity profile stays unchanged.
        ["action": "remove", "id": id, "confirm": true]
    }

    static func enable(id: String, enabled: Bool) -> ToolArguments {
        ["action": enabled ? "enable" : "disable", "id": id, "confirm": true]
    }

    static func setPrimary(id: String) -> ToolArguments {
        ["action": "set-primary", "id": id, "confirm": true]
    }

    static func settings(
        enabled: Bool? = nil,
        emailNotifications: Bool? = nil,
        macNotifications: Bool? = nil,
        monthly: Bool? = nil
    ) -> ToolArguments {
        var arguments: ToolArguments = ["action": "settings", "confirm": true]
        if let enabled { arguments["enabled"] = enabled }
        if let emailNotifications { arguments["email_notifications"] = emailNotifications }
        if let macNotifications { arguments["mac_notifications"] = macNotifications }
        if let monthly { arguments["monthly"] = monthly }
        return arguments
    }
}

/// View model for the monitored-assets sheet/page (#1457).
@MainActor
final class MonitoringAssetsViewModel: ObservableObject {
    typealias Loader = () async throws -> MonitorAssetsResponse
    typealias Updater = (ToolArguments) async throws -> MonitorAssetsResponse

    @Published var state: ViewState<MonitorAssetsResponse> = .idle
    @Published private(set) var actionNotice: String?
    @Published private(set) var actionError: String?
    @Published private(set) var isUpdating = false

    private let load: Loader
    private let update: Updater

    init(
        load: @escaping Loader = MonitoringSource.list,
        update: @escaping Updater = MonitoringSource.update
    ) {
        self.load = load
        self.update = update
    }

    var assets: [MonitoredAsset] {
        let all = state.value?.assets ?? []
        return all.sorted { lhs, rhs in
            if lhs.isPrimary != rhs.isPrimary { return lhs.isPrimary }
            if lhs.isEnabled != rhs.isEnabled { return lhs.isEnabled }
            return lhs.value.localizedCaseInsensitiveCompare(rhs.value) == .orderedAscending
        }
    }
    var settings: MonitoringSettings? { state.value?.settings }
    var monitoring: MonitoringSummary? { state.value?.monitoring }
    var isLoading: Bool { state.isLoading }
    var errorMessage: String? { state.errorMessage }
    var isEmpty: Bool { state.value?.assets.isEmpty ?? true }

    func refresh() async {
        state = .loading
        actionError = nil
        do {
            state = .loaded(try await load())
        } catch {
            state = .failed(error.localizedDescription)
        }
    }

    /// Adds an asset. Returns true after the backend confirmed the updated list.
    @discardableResult
    func add(value: String, kind: String = "email") async -> Bool {
        let trimmed = value.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else {
            actionError = L("Enter an email address to add.")
            return false
        }
        if kind.lowercased() == "email", !trimmed.contains("@") {
            actionError = L("Enter a valid email address.")
            return false
        }
        return await apply(MonitoringUpdateRequest.add(value: trimmed, kind: kind),
                           success: L("Asset added."))
    }

    @discardableResult
    func remove(_ asset: MonitoredAsset) async -> Bool {
        await apply(
            MonitoringUpdateRequest.remove(id: asset.id),
            success: L("Monitoring stopped for this asset. The identity profile is unchanged."))
    }

    @discardableResult
    func setEnabled(_ enabled: Bool, for asset: MonitoredAsset) async -> Bool {
        await apply(
            MonitoringUpdateRequest.enable(id: asset.id, enabled: enabled),
            success: enabled ? L("Monitoring enabled.") : L("Monitoring disabled."))
    }

    @discardableResult
    func setPrimary(_ asset: MonitoredAsset) async -> Bool {
        await apply(MonitoringUpdateRequest.setPrimary(id: asset.id), success: L("Primary address updated."))
    }

    @discardableResult
    private func apply(_ arguments: ToolArguments, success: String) async -> Bool {
        actionNotice = nil
        actionError = nil
        isUpdating = true
        defer { isUpdating = false }
        do {
            state = .loaded(try await update(arguments))
            actionNotice = success
            return true
        } catch {
            actionError = error.localizedDescription
            return false
        }
    }
}

/// Settings companion for the monitoring master switch and notification
/// channels (#1457). The macOS permission prompt is requested only after the
/// user enables that channel; disabling clears notifications immediately.
@MainActor
final class MonitoringSettingsViewModel: ObservableObject {
    typealias Loader = () async throws -> MonitorAssetsResponse
    typealias Updater = (ToolArguments) async throws -> MonitorAssetsResponse

    @Published var state: ViewState<MonitorAssetsResponse> = .idle
    @Published private(set) var actionNotice: String?
    @Published private(set) var actionError: String?
    @Published private(set) var isUpdating = false

    private let load: Loader
    private let update: Updater
    private let notifier: any LocalNotificationCenter

    init(
        load: @escaping Loader = MonitoringSource.list,
        update: @escaping Updater = MonitoringSource.update,
        notifier: (any LocalNotificationCenter)? = nil
    ) {
        self.load = load
        self.update = update
        self.notifier = notifier ?? SystemNotificationCenter()
    }

    var settings: MonitoringSettings? { state.value?.settings }
    var monitoring: MonitoringSummary? { state.value?.monitoring }
    var isLoading: Bool { state.isLoading }
    var errorMessage: String? { state.errorMessage }

    func refresh() async {
        state = .loading
        actionError = nil
        do {
            state = .loaded(try await load())
        } catch {
            state = .failed(error.localizedDescription)
        }
    }

    @discardableResult
    func setEnabled(_ enabled: Bool) async -> Bool {
        await apply(
            MonitoringUpdateRequest.settings(enabled: enabled),
            success: enabled ? L("Breach monitoring enabled.") : L("Breach monitoring disabled."))
    }

    @discardableResult
    func setEmailNotifications(_ enabled: Bool) async -> Bool {
        await apply(
            MonitoringUpdateRequest.settings(emailNotifications: enabled),
            success: enabled ? L("Email notifications enabled.") : L("Email notifications disabled."))
    }

    @discardableResult
    func setMonthly(_ enabled: Bool) async -> Bool {
        await apply(
            MonitoringUpdateRequest.settings(monthly: enabled),
            success: enabled ? L("Monthly re-check enabled.") : L("Monthly re-check disabled."))
    }

    /// Enabling persists the channel first and then asks macOS for permission.
    /// Disabling clears delivered/pending notifications and persists the off state.
    @discardableResult
    func setMacNotifications(_ enabled: Bool) async -> Bool {
        if enabled {
            guard await apply(
                MonitoringUpdateRequest.settings(macNotifications: true),
                success: L("macOS notifications enabled.")) else { return false }
            let granted = await notifier.requestAuthorization()
            if !granted {
                _ = await apply(MonitoringUpdateRequest.settings(macNotifications: false), success: "")
                actionNotice = nil
                actionError = L("macOS did not allow notifications. Allow them in System Settings and try again.")
                return false
            }
            return true
        }
        notifier.clearAll()
        return await apply(
            MonitoringUpdateRequest.settings(macNotifications: false),
            success: L("macOS notifications disabled."))
    }

    @discardableResult
    private func apply(_ arguments: ToolArguments, success: String) async -> Bool {
        actionError = nil
        isUpdating = true
        defer { isUpdating = false }
        do {
            state = .loaded(try await update(arguments))
            actionNotice = success.isEmpty ? nil : success
            return true
        } catch {
            actionError = error.localizedDescription
            return false
        }
    }
}
