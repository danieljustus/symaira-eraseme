import Foundation

/// Unix seconds helper for the monitoring and footprint API (#1450, #1463).
/// The backend sends `int` seconds; dates are always shown in the user's
/// locale and time zone.
extension Int {
    var unixDate: Date { Date(timeIntervalSince1970: TimeInterval(self)) }

    var formattedUnixDate: String {
        unixDate.formatted(.dateTime.year().month().day())
    }

    var formattedUnixDateTime: String {
        unixDate.formatted(.dateTime.year().month().day().hour().minute())
    }
}

/// Monitored assets by kind from `monitor_assets_list` and `get_dashboard_data`.
struct MonitoringKindCounts: Codable, Sendable, Equatable {
    let email: Int
    let username: Int

    init(email: Int, username: Int) {
        self.email = email
        self.username = username
    }

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        email = try container.decodeIfPresent(Int.self, forKey: .email) ?? 0
        username = try container.decodeIfPresent(Int.self, forKey: .username) ?? 0
    }

    var total: Int { email + username }
}

/// Aggregate monitoring state shared by the dashboard card and asset list.
struct MonitoringSummary: Codable, Sendable, Equatable {
    let enabled: Bool
    let unresolved: Int
    let resolved: Int
    let byKind: MonitoringKindCounts
    let lastChecked: Int?

    enum CodingKeys: String, CodingKey {
        case enabled, unresolved, resolved
        case byKind = "by_kind"
        case lastChecked = "last_checked"
    }
}

/// Monitoring preferences from `monitor_assets_list`.
struct MonitoringSettings: Codable, Sendable, Equatable {
    let enabled: Bool
    let emailNotifications: Bool
    let macNotifications: Bool
    let monthly: Bool

    enum CodingKeys: String, CodingKey {
        case enabled, monthly
        case emailNotifications = "email_notifications"
        case macNotifications = "mac_notifications"
    }
}

/// One monitored email address or username.
struct MonitoredAsset: Codable, Identifiable, Sendable, Equatable {
    let id: String
    let kind: String
    let value: String
    let source: String
    let primary: Bool
    let enabled: Bool
    let unresolved: Int
    let lastChecked: Int?

    enum CodingKeys: String, CodingKey {
        case id, kind, value, source, primary, enabled, unresolved
        case lastChecked = "last_checked"
    }

    var isEmail: Bool { kind.lowercased() == "email" }
    var isPrimary: Bool { primary }
    var isEnabled: Bool { enabled }
    var isProfileSourced: Bool { source.lowercased() == "profile" }
    var lastCheckedDate: Date? { lastChecked.map { Date(timeIntervalSince1970: TimeInterval($0)) } }
}

/// Pending local notification marker from `monitor_assets_list`.
struct MonitoringNotification: Codable, Identifiable, Sendable, Equatable {
    let id: String
    let kind: String

    var isFootprint: Bool { kind.lowercased() == "footprint" }
}

/// Full response of `monitor_assets_list` / `monitor_assets_update`.
struct MonitorAssetsResponse: Codable, Sendable, Equatable {
    let assets: [MonitoredAsset]
    let settings: MonitoringSettings
    let monitoring: MonitoringSummary
    let notifications: [MonitoringNotification]
}
