import XCTest
@testable import SymairaEraseMe

@MainActor
final class EventLog {
    var events: [String] = []
}

@MainActor
final class FakeNotifier: LocalNotificationCenter {
    var grant: Bool
    var requestCount = 0
    var clearCount = 0
    var posted: [(id: String, title: String, body: String)] = []
    private let log: EventLog?

    init(grant: Bool = true, log: EventLog? = nil) {
        self.grant = grant
        self.log = log
    }

    func requestAuthorization() async -> Bool {
        requestCount += 1
        log?.events.append("request")
        return grant
    }

    func post(id: String, title: String, body: String) async {
        posted.append((id, title, body))
        log?.events.append("post:\(id)")
    }

    func clearAll() {
        clearCount += 1
        log?.events.append("clear")
    }
}

/// In-memory stand-in for `monitor_assets_list` / `monitor_assets_update`.
@MainActor
final class FakeMonitoringBackend {
    var assets: [MonitoredAsset]
    var settings: MonitoringSettings
    var monitoring: MonitoringSummary
    var notifications: [MonitoringNotification]
    var payloads: [ToolArguments] = []
    var log: EventLog?
    /// The fake never edits an identity profile, so removing a profile-sourced
    /// asset leaves it intact by construction; the test also checks the payload.
    var profileUntouched = true

    init(
        assets: [MonitoredAsset] = [],
        settings: MonitoringSettings = MonitoringSettings(
            enabled: false, emailNotifications: false, macNotifications: false, monthly: false),
        notifications: [MonitoringNotification] = []
    ) {
        self.assets = assets
        self.settings = settings
        self.notifications = notifications
        self.monitoring = MonitoringSummary(
            enabled: settings.enabled,
            unresolved: assets.reduce(0) { $0 + $1.unresolved },
            resolved: 0,
            byKind: MonitoringKindCounts(
                email: assets.filter { $0.kind == "email" }.count,
                username: assets.filter { $0.kind == "username" }.count),
            lastChecked: 1_760_000_000)
    }

    func response() -> MonitorAssetsResponse {
        MonitorAssetsResponse(
            assets: assets, settings: settings, monitoring: monitoring, notifications: notifications)
    }

    func update(_ payload: ToolArguments) throws -> MonitorAssetsResponse {
        payloads.append(payload)
        guard payload["confirm"] as? Bool == true else {
            throw MCPClientError.toolCallFailed("missing confirmation")
        }
        let action = payload["action"] as? String ?? ""
        let id = payload["id"] as? String ?? ""
        switch action {
        case "add":
            let value = payload["value"] as? String ?? ""
            let kind = payload["kind"] as? String ?? "email"
            assets.append(MonitoredAsset(
                id: "user-\(assets.count + 1)", kind: kind, value: value, source: "user",
                primary: false, enabled: true, unresolved: 0, lastChecked: nil))
        case "remove":
            assets.removeAll { $0.id == id }
        case "enable", "disable":
            assets = assets.map { asset in
                guard asset.id == id else { return asset }
                return copy(asset, enabled: action == "enable")
            }
        case "set-primary":
            assets = assets.map { copy($0, primary: $0.id == id) }
        case "settings":
            let enabled = payload["enabled"] as? Bool ?? settings.enabled
            let email = payload["email_notifications"] as? Bool ?? settings.emailNotifications
            let mac = payload["mac_notifications"] as? Bool ?? settings.macNotifications
            let monthly = payload["monthly"] as? Bool ?? settings.monthly
            settings = MonitoringSettings(
                enabled: enabled, emailNotifications: email, macNotifications: mac, monthly: monthly)
            if let macValue = payload["mac_notifications"] as? Bool {
                log?.events.append("update:mac_notifications=\(macValue)")
            }
        case "ack":
            notifications.removeAll { $0.id == id }
        default:
            break
        }
        monitoring = MonitoringSummary(
            enabled: settings.enabled,
            unresolved: assets.reduce(0) { $0 + $1.unresolved },
            resolved: monitoring.resolved,
            byKind: MonitoringKindCounts(
                email: assets.filter { $0.kind == "email" }.count,
                username: assets.filter { $0.kind == "username" }.count),
            lastChecked: monitoring.lastChecked)
        return response()
    }

    private func copy(
        _ asset: MonitoredAsset, enabled: Bool? = nil, primary: Bool? = nil
    ) -> MonitoredAsset {
        MonitoredAsset(
            id: asset.id, kind: asset.kind, value: asset.value, source: asset.source,
            primary: primary ?? asset.primary, enabled: enabled ?? asset.enabled,
            unresolved: asset.unresolved, lastChecked: asset.lastChecked)
    }
}

/// #1457: assets, settings, notifications and the confirmation contract.
@MainActor
final class MonitoringAssetsViewModelTests: XCTestCase {
    private func fixtureResponse() throws -> MonitorAssetsResponse {
        let json = """
        {"assets":[
           {"id":"asset-1","kind":"email","value":"me@example.com","source":"profile",
            "primary":true,"enabled":true,"unresolved":2,"last_checked":1760000000},
           {"id":"asset-2","kind":"username","value":"me","source":"user",
            "primary":false,"enabled":false,"unresolved":0}
         ],
         "settings":{"enabled":true,"email_notifications":false,
                     "mac_notifications":false,"monthly":true},
         "monitoring":{"enabled":true,"unresolved":2,"resolved":5,
                       "by_kind":{"email":1,"username":1},"last_checked":1760000000},
         "notifications":[{"id":"n-1","kind":"alert"},{"id":"n-2","kind":"footprint"}]}
        """
        return try JSONDecoder().decode(MonitorAssetsResponse.self, from: Data(json.utf8))
    }

    func testDecodesAssetsSettingsMonitoringAndNotifications() throws {
        let response = try fixtureResponse()
        XCTAssertEqual(response.assets.count, 2)
        XCTAssertEqual(response.assets[0].lastCheckedDate, Date(timeIntervalSince1970: 1_760_000_000))
        XCTAssertTrue(response.assets[0].isProfileSourced)
        XCTAssertTrue(response.assets[0].isPrimary)
        XCTAssertFalse(response.assets[1].isEnabled)
        XCTAssertEqual(response.settings.monthly, true)
        XCTAssertEqual(response.settings.emailNotifications, false)
        XCTAssertEqual(response.monitoring.byKind.total, 2)
        XCTAssertEqual(response.notifications.map(\.id), ["n-1", "n-2"])
        XCTAssertTrue(response.notifications[1].isFootprint)
    }

    func testUpdatePayloadsCarryConfirmationAndRemoveOnlyTargetsMonitoring() {
        let add = MonitoringUpdateRequest.add(value: "a@example.com", kind: "email")
        XCTAssertEqual(add["action"] as? String, "add")
        XCTAssertEqual(add["value"] as? String, "a@example.com")
        XCTAssertEqual(add["kind"] as? String, "email")
        XCTAssertEqual(add["confirm"] as? Bool, true)

        let remove = MonitoringUpdateRequest.remove(id: "asset-1")
        XCTAssertEqual(Set(remove.keys), ["action", "id", "confirm"])
        XCTAssertEqual(remove["action"] as? String, "remove")
        XCTAssertEqual(remove["id"] as? String, "asset-1")
        XCTAssertNil(remove["profile"])
        XCTAssertEqual(remove["confirm"] as? Bool, true)

        XCTAssertEqual(MonitoringUpdateRequest.enable(id: "a", enabled: true)["action"] as? String, "enable")
        XCTAssertEqual(MonitoringUpdateRequest.enable(id: "a", enabled: false)["action"] as? String, "disable")
        XCTAssertEqual(MonitoringUpdateRequest.setPrimary(id: "a")["action"] as? String, "set-primary")

        let settings = MonitoringUpdateRequest.settings(macNotifications: true)
        XCTAssertEqual(Set(settings.keys), ["action", "mac_notifications", "confirm"])
        XCTAssertEqual(settings["action"] as? String, "settings")
        XCTAssertEqual(settings["confirm"] as? Bool, true)
    }

    func testAssetEditsRoundTripAndSurviveRestart() async throws {
        let backend = FakeMonitoringBackend(
            assets: try fixtureResponse().assets,
            settings: try fixtureResponse().settings)
        let vm = MonitoringAssetsViewModel(load: { backend.response() }, update: { try backend.update($0) })
        await vm.refresh()
        XCTAssertEqual(vm.assets.map(\.id), ["asset-1", "asset-2"])

        let added = await vm.add(value: "new@example.com")
        XCTAssertTrue(added)
        XCTAssertTrue(backend.assets.contains { $0.value == "new@example.com" && $0.source == "user" })

        let addedAsset = try XCTUnwrap(backend.assets.first { $0.value == "new@example.com" })
        let disabled = await vm.setEnabled(false, for: addedAsset)
        XCTAssertTrue(disabled)
        XCTAssertEqual(backend.assets.first { $0.id == addedAsset.id }?.enabled, false)

        let primary = await vm.setPrimary(addedAsset)
        XCTAssertTrue(primary)
        XCTAssertEqual(backend.assets.filter(\.primary).map(\.value), ["new@example.com"])

        // Simulated app restart: a fresh view model reads the same backend state.
        let restarted = MonitoringAssetsViewModel(load: { backend.response() }, update: { try backend.update($0) })
        await restarted.refresh()
        XCTAssertEqual(restarted.assets.first?.value, "new@example.com")
        XCTAssertTrue(restarted.assets.first?.isPrimary ?? false)
        XCTAssertEqual(restarted.settings?.enabled, true)
    }

    func testRemovingProfileSourcedAddressLeavesIdentityProfileUnchanged() async throws {
        let backend = FakeMonitoringBackend(
            assets: try fixtureResponse().assets,
            settings: try fixtureResponse().settings)
        let vm = MonitoringAssetsViewModel(load: { backend.response() }, update: { try backend.update($0) })
        await vm.refresh()
        let profileAsset = try XCTUnwrap(vm.assets.first { $0.isProfileSourced })

        let removed = await vm.remove(profileAsset)
        XCTAssertTrue(removed)
        let payload = try XCTUnwrap(backend.payloads.last)
        XCTAssertEqual(payload["action"] as? String, "remove")
        XCTAssertEqual(payload["id"] as? String, profileAsset.id)
        XCTAssertEqual(payload["confirm"] as? Bool, true)
        XCTAssertFalse(backend.assets.contains { $0.id == profileAsset.id })
        XCTAssertTrue(backend.profileUntouched)
        XCTAssertEqual(backend.payloads.count, 1, "Only monitoring was written")
    }

    func testAddValidationRejectsEmptyAndInvalidEmailWithoutWriting() async throws {
        let backend = FakeMonitoringBackend()
        let vm = MonitoringAssetsViewModel(load: { backend.response() }, update: { try backend.update($0) })
        await vm.refresh()
        let empty = await vm.add(value: "   ")
        XCTAssertFalse(empty)
        XCTAssertEqual(vm.actionError, L("Enter an email address to add."))
        let invalid = await vm.add(value: "not-an-email")
        XCTAssertFalse(invalid)
        XCTAssertEqual(vm.actionError, L("Enter a valid email address."))
        XCTAssertTrue(backend.payloads.isEmpty)
    }

    func testPermissionRequestedOnlyAfterEnablingMacChannelAndDisablingClears() async throws {
        let log = EventLog()
        let notifier = FakeNotifier(grant: true, log: log)
        let backend = FakeMonitoringBackend(settings: try fixtureResponse().settings)
        backend.log = log
        let vm = MonitoringSettingsViewModel(
            load: { backend.response() },
            update: { try backend.update($0) },
            notifier: notifier)
        await vm.refresh()
        XCTAssertEqual(notifier.requestCount, 0, "Launch and refresh never prompt for permission")
        XCTAssertTrue(log.events.isEmpty)

        let enabled = await vm.setMacNotifications(true)
        XCTAssertTrue(enabled)
        XCTAssertEqual(log.events, ["update:mac_notifications=true", "request"])
        XCTAssertEqual(notifier.requestCount, 1)
        XCTAssertEqual(vm.settings?.macNotifications, true)

        let disabled = await vm.setMacNotifications(false)
        XCTAssertTrue(disabled)
        XCTAssertEqual(notifier.requestCount, 1, "Disabling does not prompt again")
        XCTAssertEqual(notifier.clearCount, 1)
        XCTAssertEqual(log.events, [
            "update:mac_notifications=true", "request",
            "clear", "update:mac_notifications=false",
        ])
        XCTAssertEqual(vm.settings?.macNotifications, false)
        let lastPayload = try XCTUnwrap(backend.payloads.last)
        XCTAssertEqual(lastPayload["mac_notifications"] as? Bool, false)
        XCTAssertEqual(lastPayload["confirm"] as? Bool, true)
    }

    func testDeniedPermissionRevertsMacChannel() async throws {
        let log = EventLog()
        let notifier = FakeNotifier(grant: false, log: log)
        let backend = FakeMonitoringBackend(settings: try fixtureResponse().settings)
        backend.log = log
        let vm = MonitoringSettingsViewModel(
            load: { backend.response() },
            update: { try backend.update($0) },
            notifier: notifier)
        await vm.refresh()
        let result = await vm.setMacNotifications(true)
        XCTAssertFalse(result)
        XCTAssertEqual(notifier.requestCount, 1)
        XCTAssertEqual(vm.settings?.macNotifications, false)
        XCTAssertNotNil(vm.actionError)
        XCTAssertEqual(log.events, [
            "update:mac_notifications=true", "request", "update:mac_notifications=false",
        ])
    }

    func testMasterSwitchConfirmationPayloadHasNoChannels() async throws {
        let backend = FakeMonitoringBackend()
        let vm = MonitoringSettingsViewModel(
            load: { backend.response() },
            update: { try backend.update($0) },
            notifier: FakeNotifier())
        await vm.refresh()
        let done = await vm.setEnabled(true)
        XCTAssertTrue(done)
        let payload = try XCTUnwrap(backend.payloads.last)
        XCTAssertEqual(payload["action"] as? String, "settings")
        XCTAssertEqual(payload["enabled"] as? Bool, true)
        XCTAssertEqual(payload["confirm"] as? Bool, true)
        XCTAssertNil(payload["mac_notifications"])
        XCTAssertEqual(vm.settings?.enabled, true)
    }
}

/// #1457: local notification delivery and acknowledgement.
@MainActor
final class AlertNotificationCoordinatorTests: XCTestCase {
    private func response(
        mac: Bool, notifications: [MonitoringNotification]
    ) -> MonitorAssetsResponse {
        MonitorAssetsResponse(
            assets: [],
            settings: MonitoringSettings(
                enabled: true, emailNotifications: false, macNotifications: mac, monthly: false),
            monitoring: MonitoringSummary(
                enabled: true, unresolved: 0, resolved: 0,
                byKind: MonitoringKindCounts(email: 0, username: 0), lastChecked: nil),
            notifications: notifications)
    }

    func testDisabledChannelDeliversAndAcknowledgesNothing() async {
        let notifier = FakeNotifier()
        var payloads: [ToolArguments] = []
        let coordinator = AlertNotificationCoordinator(
            notifier: notifier,
            load: { self.response(mac: false, notifications: [MonitoringNotification(id: "n1", kind: "alert")]) },
            ack: { id in
                payloads.append(["action": "ack", "id": id, "confirm": true])
                return self.response(mac: false, notifications: [])
            })
        await coordinator.checkOnce()
        XCTAssertTrue(notifier.posted.isEmpty)
        XCTAssertTrue(payloads.isEmpty)
        XCTAssertTrue(coordinator.deliveredIDs.isEmpty)
    }

    func testEnabledChannelPostsEachPendingNotificationOnceAndAcknowledges() async {
        let notifier = FakeNotifier()
        var payloads: [ToolArguments] = []
        let pending = [
            MonitoringNotification(id: "n-alert", kind: "alert"),
            MonitoringNotification(id: "n-foot", kind: "footprint"),
        ]
        let coordinator = AlertNotificationCoordinator(
            notifier: notifier,
            load: { self.response(mac: true, notifications: pending) },
            ack: { id in
                payloads.append(["action": "ack", "id": id, "confirm": true])
                return self.response(mac: true, notifications: pending.filter { $0.id != id })
            })
        await coordinator.checkOnce()
        XCTAssertEqual(notifier.posted.map(\.id), ["n-alert", "n-foot"])
        XCTAssertEqual(notifier.posted[0].title, L("New Breach Alert"))
        XCTAssertEqual(notifier.posted[1].title, L("New Footprint Finding"))
        XCTAssertEqual(payloads.count, 2)
        XCTAssertEqual(payloads[0]["action"] as? String, "ack")
        XCTAssertEqual(payloads[0]["id"] as? String, "n-alert")
        XCTAssertEqual(payloads[0]["confirm"] as? Bool, true)
        XCTAssertEqual(coordinator.deliveredIDs, ["n-alert", "n-foot"])

        // A second poll with the same markers posts nothing again.
        await coordinator.checkOnce()
        XCTAssertEqual(notifier.posted.count, 2)
        XCTAssertEqual(payloads.count, 2)
    }

    func testFailedAckLeavesMarkerForTheNextPoll() async {
        let notifier = FakeNotifier()
        var attempts = 0
        let coordinator = AlertNotificationCoordinator(
            notifier: notifier,
            load: { self.response(mac: true, notifications: [MonitoringNotification(id: "n1", kind: "alert")]) },
            ack: { _ in
                attempts += 1
                if attempts == 1 { throw MCPClientError.toolCallFailed("temporary") }
                return self.response(mac: true, notifications: [])
            })
        await coordinator.checkOnce()
        XCTAssertTrue(coordinator.deliveredIDs.isEmpty)
        XCTAssertEqual(notifier.posted.count, 1)

        await coordinator.checkOnce()
        XCTAssertEqual(coordinator.deliveredIDs, ["n1"])
        XCTAssertEqual(notifier.posted.count, 2)
        XCTAssertEqual(attempts, 2)
    }
}
