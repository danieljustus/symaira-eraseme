import Foundation

/// One remediation step of a breach alert.
struct AlertStep: Codable, Identifiable, Sendable, Equatable {
    let id: String
    let text: String
    let done: Bool
}

/// One breach alert from `monitor_alerts_list` / `monitor_alerts_show` (#1451).
struct BreachAlert: Codable, Identifiable, Sendable, Equatable {
    let id: String
    let assetId: String
    let address: String
    let breach: String
    let domain: String
    let breachDate: String
    let classes: [String]
    let passwordRisk: String
    let records: Int
    let description: String
    let sources: [String]
    let risk: String
    let state: String
    let discoveredAt: Int
    let resolvedAt: Int?
    let steps: [AlertStep]
    let readyToResolve: Bool

    enum CodingKeys: String, CodingKey {
        case id, address, breach, domain, classes, records, description, sources, risk, state, steps
        case assetId = "asset_id"
        case breachDate = "breach_date"
        case passwordRisk = "password_risk"
        case discoveredAt = "discovered_at"
        case resolvedAt = "resolved_at"
        case readyToResolve = "ready_to_resolve"
    }

    var discoveredDate: Date { Date(timeIntervalSince1970: TimeInterval(discoveredAt)) }
    var resolvedDate: Date? { resolvedAt.map { Date(timeIntervalSince1970: TimeInterval($0)) } }

    /// Normalised backend state; unknown values stay visible as raw text.
    var normalizedState: String { state.lowercased() }

    var isUnresolved: Bool { normalizedState != "resolved" }

    /// Affected service, or the explicit "unknown" wording when the provider
    /// did not report a domain (#1456).
    var serviceDisplay: String {
        let trimmed = domain.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? L("unknown") : trimmed
    }

    /// Plain-language risk with an explicit word, so risk is never conveyed by
    /// colour alone (NN-6, #1456).
    var riskDisplay: String {
        switch risk.lowercased() {
        case "high": return L("High risk")
        case "medium": return L("Medium risk")
        case "low": return L("Low risk")
        default: return risk.capitalized
        }
    }

    /// VoiceOver announcement for the row, including risk, breach, service and address.
    var accessibilitySummary: String {
        String(
            format: L("%@: %@ at %@ for %@"),
            riskDisplay, breach, serviceDisplay, address)
    }
}

/// Response of `monitor_alerts_list`.
struct AlertsListResponse: Codable, Sendable, Equatable {
    let alerts: [BreachAlert]
    let unresolved: Int
    let resolved: Int
}
