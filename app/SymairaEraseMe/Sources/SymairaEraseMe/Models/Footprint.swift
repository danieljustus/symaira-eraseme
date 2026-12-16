import Foundation

/// One profile entry of the footprint inventory (#1463).
struct FootprintProfile: Codable, Identifiable, Sendable, Equatable {
    let id: String
    let platform: String
    let category: String
    let username: String
    let url: String
    let state: String

    /// Profiles that still represent an active footprint. Unknown states stay
    /// visible instead of being silently dropped.
    var isActive: Bool { state.lowercased() != "removed" }
}

/// One activity or timeline event.
struct FootprintEvent: Codable, Identifiable, Sendable, Equatable {
    let id: String
    let type: String
    let title: String
    let timestamp: Int

    var timestampDate: Date { Date(timeIntervalSince1970: TimeInterval(timestamp)) }
}

/// One location exposure from the inventory inventory. `precision` is `city`
/// or `exact`; the map respects it (#1464).
struct FootprintLocation: Codable, Identifiable, Sendable, Equatable {
    let latitude: Double
    let longitude: Double
    let precision: String
    let label: String

    var id: String { "\(latitude),\(longitude),\(precision),\(label)" }
    var isExact: Bool { precision.lowercased() == "exact" }
}

/// One action-plan item. Completion is kept locally in Swift (#1464).
struct FootprintPlanItem: Codable, Identifiable, Sendable, Equatable {
    let id: String
    let text: String
    let links: [String]
    let done: Bool
}

/// Response of `footprint_overview`.
struct FootprintOverview: Codable, Sendable, Equatable {
    let score: Int
    let level: String
    let summary: String
    let topRisks: [String]
    let profiles: [FootprintProfile]
    let activity: [FootprintEvent]
    let timeline: [FootprintEvent]
    let locations: [FootprintLocation]
    let plan: [FootprintPlanItem]
    let reportHtml: String

    enum CodingKeys: String, CodingKey {
        case score, level, summary, profiles, activity, timeline, locations, plan
        case topRisks = "top_risks"
        case reportHtml = "report_html"
    }

    /// Level label with an explicit word so the score never relies on colour
    /// alone (NN-6, #1464).
    var levelDisplay: String {
        switch level.lowercased() {
        case "low": return L("Low")
        case "medium": return L("Medium")
        case "high": return L("High")
        case "critical": return L("Critical")
        default: return level.capitalized
        }
    }

    /// VoiceOver announcement for the score block.
    var scoreAccessibilityLabel: String {
        String(format: L("Footprint score %d of 100, %@ level"), score, levelDisplay)
    }
}

/// Response of `footprint_profiles_list`.
struct FootprintProfilesResponse: Codable, Sendable, Equatable {
    let profiles: [FootprintProfile]
}

/// Response of `footprint_timeline`.
struct FootprintTimelineResponse: Codable, Sendable, Equatable {
    let timeline: [FootprintEvent]
}
