import Darwin
import Foundation

/// Production source for the footprint overview (#1463).
@MainActor
enum FootprintSource {
    static func overview() async throws -> FootprintOverview {
        try await MCPClient.shared.callTool("footprint_overview")
    }
}

/// One action-plan row with the locally kept checklist state.
struct FootprintPlanRow: Identifiable, Equatable {
    let id: String
    let text: String
    let links: [String]
    let done: Bool
}

/// One category group in the active footprint list.
struct FootprintProfileGroup: Identifiable, Equatable {
    let category: String
    let profiles: [FootprintProfile]
    var id: String { category }
}

/// View model for the Footprint page (#1464).
@MainActor
final class FootprintViewModel: ObservableObject {
    typealias OverviewLoader = () async throws -> FootprintOverview

    enum ProfileSort: String, CaseIterable, Identifiable {
        case platform
        case category
        case state

        var id: String { rawValue }

        var label: String {
            switch self {
            case .platform: return L("Platform")
            case .category: return L("Category")
            case .state: return L("Status")
            }
        }
    }

    @Published var state: ViewState<FootprintOverview> = .idle
    /// `nil` means the unfiltered "All" chip.
    @Published var selectedCategory: String?
    /// `nil` means every timeline event type.
    @Published var selectedTimelineType: String?
    @Published var profileSort: ProfileSort = .platform
    /// Local checklist completion, keyed by plan item id. The footprint worker
    /// reports the stored state; the interactive checklist stays in Swift.
    @Published private(set) var planOverrides: [String: Bool] = [:]

    private let loadOverview: OverviewLoader

    init(loadOverview: @escaping OverviewLoader = FootprintSource.overview) {
        self.loadOverview = loadOverview
    }

    var overview: FootprintOverview? { state.value }
    var isLoading: Bool { state.isLoading }
    var errorMessage: String? { state.errorMessage }
    var score: Int { overview?.score ?? 0 }
    var levelDisplay: String { overview?.levelDisplay ?? L("Low") }
    var summary: String { overview?.summary ?? "" }
    var topRisks: [String] { overview?.topRisks ?? [] }
    var locations: [FootprintLocation] { overview?.locations ?? [] }
    var reportHtml: String { overview?.reportHtml ?? "" }
    var hasReport: Bool { !reportHtml.isEmpty }

    /// Distinct profile categories in stable alphabetical order.
    var categories: [String] {
        let values = Set((overview?.profiles ?? []).map(\.category))
        return values.sorted { $0.localizedCaseInsensitiveCompare($1) == .orderedAscending }
    }

    /// Profiles after the category chip and sort picker.
    var filteredProfiles: [FootprintProfile] {
        let all = overview?.profiles ?? []
        let filtered = all.filter { profile in
            selectedCategory == nil || profile.category == selectedCategory
        }
        return filtered.sorted { lhs, rhs in
            switch profileSort {
            case .platform:
                let order = lhs.platform.localizedCaseInsensitiveCompare(rhs.platform)
                if order != .orderedSame { return order == .orderedAscending }
                return lhs.username.localizedCaseInsensitiveCompare(rhs.username) == .orderedAscending
            case .category:
                let order = lhs.category.localizedCaseInsensitiveCompare(rhs.category)
                if order != .orderedSame { return order == .orderedAscending }
                return lhs.platform.localizedCaseInsensitiveCompare(rhs.platform) == .orderedAscending
            case .state:
                let order = lhs.state.localizedCaseInsensitiveCompare(rhs.state)
                if order != .orderedSame { return order == .orderedAscending }
                return lhs.platform.localizedCaseInsensitiveCompare(rhs.platform) == .orderedAscending
            }
        }
    }

    /// Profiles grouped by category for the active footprint list.
    var profileGroups: [FootprintProfileGroup] {
        let profiles = filteredProfiles
        let order = selectedCategory.map { [$0] } ?? categories
        return order.compactMap { category in
            let members = profiles.filter { $0.category == category }
            return members.isEmpty ? nil : FootprintProfileGroup(category: category, profiles: members)
        }
    }

    /// Event types offered as timeline filter chips.
    var timelineTypes: [String] {
        let values = Set((overview?.timeline ?? []).map(\.type))
        return values.sorted { $0.localizedCaseInsensitiveCompare($1) == .orderedAscending }
    }

    /// Timeline events narrowed by the type chip, newest first.
    var filteredTimeline: [FootprintEvent] {
        let events = (overview?.timeline ?? []).filter { event in
            selectedTimelineType == nil || event.type == selectedTimelineType
        }
        return events.sorted { lhs, rhs in
            if lhs.timestamp != rhs.timestamp { return lhs.timestamp > rhs.timestamp }
            return lhs.id < rhs.id
        }
    }

    /// Activity events from the overview, newest first.
    var activityEvents: [FootprintEvent] {
        (overview?.activity ?? []).sorted { lhs, rhs in
            if lhs.timestamp != rhs.timestamp { return lhs.timestamp > rhs.timestamp }
            return lhs.id < rhs.id
        }
    }

    /// Action-plan checklist with local completion applied.
    var planItems: [FootprintPlanRow] {
        (overview?.plan ?? []).map { item in
            FootprintPlanRow(
                id: item.id, text: item.text, links: item.links,
                done: planOverrides[item.id] ?? item.done)
        }
    }

    func refresh() async {
        state = .loading
        do {
            state = .loaded(try await loadOverview())
        } catch {
            state = .failed(error.localizedDescription)
        }
    }

    func togglePlanItem(_ id: String) {
        guard let item = overview?.plan.first(where: { $0.id == id }) else { return }
        let current = planOverrides[id] ?? item.done
        planOverrides[id] = !current
    }

    func selectCategory(_ category: String?) {
        selectedCategory = category
    }

    func selectTimelineType(_ type: String?) {
        selectedTimelineType = type
    }

    /// Writes the backend-provided redacted HTML report to the chosen file
    /// (#1464). The backend owns report generation; the app only saves it.
    /// The report can contain exact coordinates, so the sibling temporary is
    /// created owner-only (0600) and replaces the target only after a full
    /// write; a failed export leaves an existing report untouched.
    func exportReport(to url: URL) throws {
        let data = Data(reportHtml.utf8)
        let directory = url.deletingLastPathComponent()
        let temporary = directory.appendingPathComponent(
            ".\(url.lastPathComponent).\(UUID().uuidString).tmp")
        let descriptor = open(temporary.path, O_WRONLY | O_CREAT | O_EXCL, 0o600)
        guard descriptor >= 0 else {
            throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
        }
        let handle = FileHandle(fileDescriptor: descriptor, closeOnDealloc: false)
        do {
            try handle.write(contentsOf: data)
            try handle.synchronize()
            try handle.close()
        } catch {
            try? handle.close()
            unlink(temporary.path)
            throw error
        }
        let renamed = temporary.withUnsafeFileSystemRepresentation { source in
            url.withUnsafeFileSystemRepresentation { destination in
                guard let source, let destination else { return Int32(-1) }
                return Darwin.rename(source, destination)
            }
        }
        if renamed != 0 {
            let code = POSIXErrorCode(rawValue: errno) ?? .EIO
            unlink(temporary.path)
            throw POSIXError(code)
        }
    }
}
