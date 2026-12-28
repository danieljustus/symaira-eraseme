import SwiftUI
import SymairaTheme

/// One width for every page, so the title stays in place between destinations.
/// CoreKit's 760 pt default is a column for cards and forms; it cut off the
/// campaign and broker tables at every window size.
enum PageLayout {
    static let maxWidth: CGFloat = 1040
}

/// Shared status badge with a visible label and semantic tone.
struct StatusBadge: View {
    let status: String

    /// Request statuses from the backend projection plus manual-task states.
    /// An immutable lookup table, nonisolated so models can read it (#1393).
    nonisolated static let vocabulary: [String: (label: String, tone: SymairaTone)] = [
        "PLANNED": (L("Planned"), .neutral),
        "SENT": (L("Sent"), .informative),
        "ACK": (L("Acknowledged"), .informative),
        "AWAITING_ACK": (L("Awaiting confirmation of receipt"), .warning),
        "AWAITING_RESPONSE": (L("Awaiting Response"), .warning),
        "AWAITING_USER_ACTION": (L("Action Needed"), .warning),
        "RE_SCAN_DUE": (L("Re-scan Due"), .informative),
        "CONFIRMED": (L("Confirmed"), .positive),
        "REJECTED": (L("Rejected"), .critical),
        "REJECTED_FINAL": (L("Rejected"), .critical),
        "OVERDUE": (L("Overdue"), .critical),
        "SEND_FAILED": (L("Send Failed"), .critical),
        "BOUNCE": (L("Bounced"), .critical),
        "ESCALATED": (L("Escalated"), .critical),
        "DPA_FILED": (L("DPA Filed"), .critical),
        "PENDING": (L("Pending"), .warning),
        "COMPLETED": (L("Completed"), .positive),
    ]

    /// Shorter labels for table cells. `SymairaBadge` never truncates, so the
    /// full "Awaiting confirmation of receipt" pill (about 221 pt) covered the
    /// next column in Requests and Calendar. The full label stays the tooltip
    /// and the accessibility label.
    static let compactLabels: [String: String] = [
        "AWAITING_ACK": L("Awaiting Receipt"),
    ]

    /// Status column width that fits the widest compact pill ("Awaiting
    /// Response", about 135 pt); the table adds its own cell padding.
    /// ponytail: fixed for the current English labels and label font; measure
    /// the widest compact label instead once labels are localized.
    static let compactColumnWidth: CGFloat = 140

    var compact = false

    /// The pill text: the compact label in tables when one exists.
    static func label(for status: String, compact: Bool) -> String {
        let full = vocabulary[status.uppercased()]?.label ?? status
        return compact ? compactLabels[status.uppercased()] ?? full : full
    }

    var body: some View {
        let entry = Self.vocabulary[status.uppercased()] ?? (status, .neutral)
        let shown = Self.label(for: status, compact: compact)
        let badge = SymairaBadge(shown, tone: entry.tone, icon: entry.tone.symairaIcon)
        if shown == entry.label {
            badge
        } else {
            badge.help(entry.label).accessibilityLabel(entry.label)
        }
    }
}

/// Summary stat card for the dashboard.

extension Label where Title == Text, Icon == SymairaIconView<Int> {
    /// Caption-sized `Label(_:symairaIcon:)` for runtime strings.
    @MainActor
    init(_ title: String, symairaIcon icon: SymairaIcon, size: CGFloat) {
        self.init {
            Text(title)
        } icon: {
            SymairaIconView(icon, size: size)
        }
    }
}

// MARK: - Page scaffold glue

/// Header refresh control. `SymairaPage` has no built-in refresh, so every page puts this
/// as the last item of its fixed-height toolbar zone; Command-R triggers it.
struct PageRefreshButton: View {
    let title: String
    let refresh: () async -> Void

    var body: some View {
        Button {
            Task { await refresh() }
        } label: {
            SymairaIconView(.refresh)
        }
        .symairaButtonStyle(.secondary)
        // ⌘R lives on the Refresh menu command now (#1412).
        .help(String(format: L("Refresh %@"), title))
        .accessibilityLabel(String(format: L("Refresh %@"), title))
        .topoProtected()
    }
}

extension ViewState {
    /// Bridge to the shared page state model rendered by `SymairaPageState`.
    var pageState: SymairaPageLoadState<T> {
        switch self {
        case .idle: .idle
        case .loading: .loading
        case .loaded(let value): .loaded(value)
        case .failed(let message): .failed(message)
        }
    }
}
