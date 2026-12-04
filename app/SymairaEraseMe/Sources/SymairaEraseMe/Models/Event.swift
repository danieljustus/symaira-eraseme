import Foundation

/// An event recorded against a removal request.
///
/// The server marshals Go `Event` structs, so the wire keys are PascalCase
/// (`ID`, `RequestID`, `OccurredAt`, `EventType`, `Payload`, `Source`).
/// Older or in-process payloads use snake_case; both decode here so a
/// shape change cannot turn the detail panel into a decoding error again
/// (#1399).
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

    init(
        eventId: Int, requestId: Int, occurredAt: String, recordedAt: String?,
        eventType: String, payloadJson: [String: AnyCodable]?, source: String
    ) {
        self.eventId = eventId
        self.requestId = requestId
        self.occurredAt = occurredAt
        self.recordedAt = recordedAt
        self.eventType = eventType
        self.payloadJson = payloadJson
        self.source = source
    }

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: DynamicKey.self)

        func decode<T: Decodable>(_ keys: [String], as type: T.Type) throws -> T? {
            for key in keys {
                if let value = try container.decodeIfPresent(
                    T.self, forKey: DynamicKey(stringValue: key)
                ) {
                    return value
                }
            }
            return nil
        }

        guard let eventId = try decode(["id", "ID"], as: Int.self) else {
            throw DecodingError.keyNotFound(
                DynamicKey(stringValue: "ID"),
                DecodingError.Context(
                    codingPath: decoder.codingPath,
                    debugDescription: "Missing event id"))
        }
        self.eventId = eventId
        self.requestId = try decode(["request_id", "RequestID"], as: Int.self) ?? 0
        self.occurredAt = try decode(["occurred_at", "OccurredAt"], as: String.self) ?? ""
        self.recordedAt = try decode(["recorded_at", "RecordedAt"], as: String.self)
        self.eventType = try decode(["event_type", "EventType"], as: String.self) ?? ""
        self.payloadJson = try decode(["payload_json", "Payload"], as: [String: AnyCodable].self)
        self.source = try decode(["source", "Source"], as: String.self) ?? "system"
    }

    var occurredDate: Date? { BackendDate.parse(occurredAt) }

    /// Same marker the dashboard event timeline uses for error rows.
    var isSendFailure: Bool { eventType.uppercased().contains("SEND_FAILED") }

    /// Decodes the `get_events` payload. The server answers a bare JSON array
    /// of PascalCase events, `null` for a request without events, and a
    /// wrapper `{request_id, events}` for older payloads.
    static func decodeList(from data: Data) throws -> [RequestEvent] {
        if let fragment = try? JSONSerialization.jsonObject(with: data, options: [.fragmentsAllowed]),
           fragment is NSNull {
            return []
        }
        let decoder = JSONDecoder()
        if let events = try? decoder.decode([RequestEvent].self, from: data) {
            return events
        }
        return try decoder.decode(EventListResponse.self, from: data).events
    }
}

/// Wrapped form of `get_events`, kept for payloads that group the events under
/// their request id.
struct EventListResponse: Codable, Sendable {
    let requestId: Int
    let events: [RequestEvent]

    enum CodingKeys: String, CodingKey {
        case requestId = "request_id"
        case events
    }

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: DynamicKey.self)
        requestId = try container.decodeIfPresent(
            Int.self, forKey: DynamicKey(stringValue: "request_id")) ?? 0
        events = try container.decode(
            [RequestEvent].self, forKey: DynamicKey(stringValue: "events"))
    }
}
