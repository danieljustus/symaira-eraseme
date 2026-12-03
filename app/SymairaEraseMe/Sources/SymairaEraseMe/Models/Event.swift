import Foundation

/// An event recorded against a removal request.
struct RequestEvent: Codable, Identifiable, Sendable {
    var id: Int { eventId }
    let eventId: Int
    let requestId: Int
    let occurredAt: String
    let recordedAt: String?
    let eventType: String
    let payloadJson: [String: AnyCodable]?
    let source: String

    enum CodingKeys: String, CodingKey {
        case eventId = "id"
        case requestId = "request_id"
        case occurredAt = "occurred_at"
        case recordedAt = "recorded_at"
        case eventType = "event_type"
        case payloadJson = "payload_json"
        case source
    }

    var occurredDate: Date? { BackendDate.parse(occurredAt) }

    /// Same marker the dashboard event timeline uses for error rows.
    var isSendFailure: Bool { eventType.uppercased().contains("SEND_FAILED") }
}

/// Response from `get_events`.
struct EventListResponse: Codable, Sendable {
    let requestId: Int
    let events: [RequestEvent]

    enum CodingKeys: String, CodingKey {
        case requestId = "request_id"
        case events
    }
}
