import Foundation

/// A removal request — used by `list_requests`, `plan_show`, and dashboard campaigns.
struct RemovalRequest: Codable, Identifiable, Sendable {
    let id: Int
    let brokerId: String
    let channel: String
    let campaignId: String
    let createdAt: String
    let jurisdiction: String
    let templateId: String
    let identitySnapshotHash: String?
    let currentStatus: String?
    let lastEventAt: String?
    let sentAt: String?
    let acknowledgedAt: String?
    let resolvedAt: String?
    let deadlineAt: String?
    let nextActionAt: String?
    let remindersSent: Int?
    let escalationLevel: Int?

    enum CodingKeys: String, CodingKey {
        case id
        case brokerId = "broker_id"
        case channel
        case campaignId = "campaign_id"
        case createdAt = "created_at"
        case jurisdiction
        case templateId = "template_id"
        case identitySnapshotHash = "identity_snapshot_hash"
        case currentStatus = "current_status"
        case lastEventAt = "last_event_at"
        case sentAt = "sent_at"
        case acknowledgedAt = "acknowledged_at"
        case resolvedAt = "resolved_at"
        case deadlineAt = "deadline_at"
        case nextActionAt = "next_action_at"
        case remindersSent = "reminders_sent"
        case escalationLevel = "escalation_level"
    }

    var createdDate: Date? { BackendDate.parse(createdAt) }
    var deadlineDate: Date? { BackendDate.parse(deadlineAt) }
    var statusDisplay: String { currentStatus ?? "UNKNOWN" }

    /// Plain-language channel name; an unknown code falls back to its words.
    var channelDisplay: String {
        switch channel.lowercased() {
        case "email": return L("Email")
        case "web_form": return L("Web form")
        default: return channel.replacingOccurrences(of: "_", with: " ").capitalized
        }
    }
}

/// Paginated response from `list_requests`: `{"page","page_size","requests","total"}`.
/// The server answers an empty page with `"requests": null`.
struct RequestListResponse: Codable, Sendable {
    let page: Int
    let pageSize: Int
    let total: Int
    let items: [RemovalRequest]

    enum CodingKeys: String, CodingKey {
        case page
        case pageSize = "page_size"
        case total
        case items = "requests"
    }

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        page = try container.decode(Int.self, forKey: .page)
        pageSize = try container.decode(Int.self, forKey: .pageSize)
        total = try container.decode(Int.self, forKey: .total)
        items = try container.decodeIfPresent([RemovalRequest].self, forKey: .items) ?? []
    }
}
