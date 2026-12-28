import Foundation

/// Who the requests are sent for, from `show-profile`. The profile can hold
/// more; the app shows the two details nearly every broker asks for.
struct IdentityProfile: Decodable, Equatable, Sendable {
    let fullName: String
    let emailAddresses: [String]?

    var email: String { emailAddresses?.first ?? "" }

    enum CodingKeys: String, CodingKey {
        case fullName = "full_name"
        case emailAddresses = "email_addresses"
    }
}

/// Response from `plan_create`.
struct PlanCreateResponse: Codable, Sendable {
    let message: String?
    let campaignId: String?
    let totalBrokers: Int?
    let planned: Int?
    let requests: [PlanRequest]?
    /// Brokers left out because the campaign already has a request for them;
    /// absent when none were.
    let skipped: Int?

    enum CodingKeys: String, CodingKey {
        case message
        case campaignId = "campaign_id"
        case totalBrokers = "total_brokers"
        case planned, requests, skipped
    }

    /// The notice after planning: how many requests were planned and, for a
    /// repeated plan, how many brokers were already in the campaign.
    var summary: String {
        if let message { return message }
        guard let planned else { return L("Campaign created") }
        let base = planned == 1
            ? String(format: L("Planned %d request"), planned)
            : String(format: L("Planned %d requests"), planned)
        guard let skipped, skipped > 0 else { return base }
        let tail = skipped == 1
            ? String(format: L("%d broker was already in the campaign"), skipped)
            : String(format: L("%d brokers were already in the campaign"), skipped)
        return "\(base); \(tail)"
    }
}

struct PlanRequest: Codable, Identifiable, Sendable {
    var id: Int { requestId }
    let requestId: Int
    let brokerId: String
    let brokerName: String
    let channel: String
    let template: String?

    enum CodingKeys: String, CodingKey {
        case requestId = "request_id"
        case brokerId = "broker_id"
        case brokerName = "broker_name"
        case channel, template
    }
}

/// Response from `execute`.
struct ExecuteResponse: Codable, Sendable {
    let message: String?
    let campaignId: String?
    let totalPlanned: Int?
    let batchSize: Int?
    let results: [ExecuteResult]?

    enum CodingKeys: String, CodingKey {
        case message
        case campaignId = "campaign_id"
        case totalPlanned = "total_planned"
        case batchSize = "batch_size"
        case results
    }
}

struct ExecuteResult: Codable, Identifiable, Sendable {
    var id: Int { requestId }
    let requestId: Int
    let success: Bool
    let dryRun: Bool?
    let error: String?
    let to: String?
    let status: String?

    /// A web form is neither sent nor failed: it waits as a manual task.
    var needsManualTask: Bool { status == "manual_action_required" }

    enum CodingKeys: String, CodingKey {
        case requestId = "request_id"
        case success
        case dryRun = "dry_run"
        case error, to, status
    }
}

