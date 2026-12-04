import Foundation

/// A manual task requiring human intervention.
struct ManualTask: Codable, Identifiable, Sendable {
    var id: Int { taskId }
    let taskId: Int
    let requestId: Int?
    let brokerId: String
    let brokerName: String
    let formUrl: String
    let reason: String
    let instructions: String
    let screenshotPath: String?
    let htmlSnapshotPath: String?
    let formFieldsJson: String?
    let status: String
    let createdAt: String
    let completedAt: String?
    let notes: String?

    enum CodingKeys: String, CodingKey {
        case taskId = "id"
        case requestId = "request_id"
        case brokerId = "broker_id"
        case brokerName = "broker_name"
        case formUrl = "form_url"
        case reason, instructions
        case screenshotPath = "screenshot_path"
        case htmlSnapshotPath = "html_snapshot_path"
        case formFieldsJson = "form_fields_json"
        case status
        case createdAt = "created_at"
        case completedAt = "completed_at"
        case notes
    }

    var createdDate: Date? { BackendDate.parse(createdAt) }

    /// Plain-language reason ("generic_error" reads as "Generic Error").
    var reasonDisplay: String {
        reason.replacingOccurrences(of: "_", with: " ").capitalized
    }
}

/// Response from `manual_tasks_list`.
struct ManualTaskListResponse: Codable, Sendable {
    let tasks: [ManualTask]
}
