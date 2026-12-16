import Foundation
import UserNotifications

/// Product-owned seam over macOS local notifications, so view-model tests can
/// verify that permission is requested only after the user enables the
/// channel (#1457) without touching the host's notification center.
@MainActor
protocol LocalNotificationCenter: AnyObject {
    /// Asks macOS for alert permission. Called only when the macOS channel is
    /// switched on by an explicit user action.
    func requestAuthorization() async -> Bool
    /// Posts one local notification with a stable identifier.
    func post(id: String, title: String, body: String) async
    /// Removes every delivered and pending product notification.
    func clearAll()
}

/// Real macOS notification center. The delegate keeps banners visible while
/// the app is frontmost, which is the normal case for a running menu window.
/// Resolving `UNUserNotificationCenter.current()` without an app bundle traps
/// the process (SwiftPM test host, bare CLI binary), so the center is created
/// lazily and only inside a real `.app` bundle.
@MainActor
final class SystemNotificationCenter: NSObject, LocalNotificationCenter, UNUserNotificationCenterDelegate {
    private var configured = false

    private func resolvedCenter() -> UNUserNotificationCenter? {
        guard Bundle.main.bundleIdentifier != nil,
              Bundle.main.bundleURL.pathExtension == "app" else { return nil }
        let center = UNUserNotificationCenter.current()
        if !configured {
            center.delegate = self
            configured = true
        }
        return center
    }

    func requestAuthorization() async -> Bool {
        guard let center = resolvedCenter() else { return false }
        return (try? await center.requestAuthorization(options: [.alert, .sound])) ?? false
    }

    func post(id: String, title: String, body: String) async {
        guard let center = resolvedCenter() else { return }
        let content = UNMutableNotificationContent()
        content.title = title
        content.body = body
        let request = UNNotificationRequest(identifier: id, content: content, trigger: nil)
        try? await center.add(request)
    }

    func clearAll() {
        guard let center = resolvedCenter() else { return }
        center.removeAllPendingNotificationRequests()
        center.removeAllDeliveredNotifications()
    }

    nonisolated func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        willPresent notification: UNNotification
    ) async -> UNNotificationPresentationOptions {
        [.banner, .sound]
    }
}

/// Production sources for pending local notifications.
@MainActor
enum NotificationSource {
    static func list() async throws -> MonitorAssetsResponse {
        try await MCPClient.shared.callTool("monitor_assets_list")
    }

    static func ack(id: String) async throws -> MonitorAssetsResponse {
        try await MCPClient.shared.callTool(
            "monitor_assets_update",
            arguments: ["action": "ack", "id": id, "confirm": true])
    }
}

/// Delivers one macOS notification for each pending alert/footprint marker
/// returned by `monitor_assets_list` and acknowledges it through
/// `monitor_assets_update` (#1457). The coordinator never requests permission:
/// only the explicit settings toggle does.
@MainActor
final class AlertNotificationCoordinator: ObservableObject {
    typealias Loader = () async throws -> MonitorAssetsResponse
    typealias Acknowledger = (String) async throws -> MonitorAssetsResponse

    /// Identifiers already posted and acknowledged in this app run.
    @Published private(set) var deliveredIDs: Set<String> = []

    private let notifier: any LocalNotificationCenter
    private let load: Loader
    private let ack: Acknowledger

    init(
        notifier: any LocalNotificationCenter = SystemNotificationCenter(),
        load: @escaping Loader = NotificationSource.list,
        ack: @escaping Acknowledger = NotificationSource.ack
    ) {
        self.notifier = notifier
        self.load = load
        self.ack = ack
    }

    /// Polls once while the app runs. Disabled channels and unreachable
    /// servers deliver nothing.
    func checkOnce() async {
        guard let response = try? await load() else { return }
        await deliverPending(in: response)
    }

    /// Posts and acknowledges each pending notification once. Returns the
    /// identifiers acknowledged in this call.
    @discardableResult
    func deliverPending(in response: MonitorAssetsResponse) async -> [String] {
        guard response.settings.macNotifications else { return [] }
        var delivered: [String] = []
        for notification in response.notifications {
            guard !deliveredIDs.contains(notification.id) else { continue }
            await notifier.post(
                id: notification.id,
                title: Self.title(for: notification),
                body: Self.body(for: notification))
            do {
                _ = try await ack(notification.id)
                deliveredIDs.insert(notification.id)
                delivered.append(notification.id)
            } catch {
                // A failed ack leaves the marker pending for the next poll.
                continue
            }
        }
        return delivered
    }

    static func title(for notification: MonitoringNotification) -> String {
        notification.isFootprint ? L("New Footprint Finding") : L("New Breach Alert")
    }

    static func body(for notification: MonitoringNotification) -> String {
        notification.isFootprint
            ? L("A new finding was added to your digital footprint report.")
            : L("A monitored address appears in a new data breach.")
    }
}
