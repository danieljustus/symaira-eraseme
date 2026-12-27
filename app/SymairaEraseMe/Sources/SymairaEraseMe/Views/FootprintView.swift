import AppKit
import MapKit
import SwiftUI
import SymairaTheme
import UniformTypeIdentifiers

/// Digital footprint page (#1464): score, top risks, profiles grouped by
/// category with filter chips, sorted active list, exposure timeline with type
/// filters, native MapKit location exposures and a local action-plan checklist.
struct FootprintView: View {
    @StateObject private var vm = FootprintViewModel()
    @ObservedObject private var commands = AppCommandCenter.shared
    @State private var cameraPosition: MapCameraPosition = .automatic
    @State private var exportError: String?

    var body: some View {
        SymairaPage(
            title: L("Footprint"),
            subtitle: L("Your digital footprint from the local inventory"),
            maxWidth: PageLayout.maxWidth
        ) {
            Spacer()
            Button(L("Export Report")) { exportReport() }
                .symairaButtonStyle(.secondary)
                .disabled(!vm.hasReport)
                .accessibilityLabel(L("Export Footprint Report"))
            PageRefreshButton(title: L("Footprint"), refresh: vm.refresh)
        } content: {
            if let exportError {
                SymairaNotice(message: exportError, tone: .critical) { self.exportError = nil }
            }
            SymairaPageState(
                state: vm.state.pageState, loading: L("Loading footprint…"),
                retry: { Task { await vm.refresh() } }
            ) { overview in
                scoreCard(overview)
                topRisksCard
                profilesCard
                timelineCard
                locationsCard
                planCard
            }
        }
        .task { await vm.refresh() }
        .onChange(of: commands.refreshToken) { _, _ in
            Task { await vm.refresh() }
        }
    }

    // MARK: - Score

    private func scoreCard(_ overview: FootprintOverview) -> some View {
        VStack(alignment: .leading, spacing: SymairaSpacing.small) {
            Text(L("Footprint Score"))
                .symairaText(.subheading)
            HStack(spacing: SymairaSpacing.large) {
                Gauge(value: Double(overview.score), in: 0...100) {
                    Text(L("Score"))
                } currentValueLabel: {
                    Text(overview.score.plainDigits)
                        .monospacedDigit()
                }
                .gaugeStyle(.accessoryLinearCapacity)
                .tint(Self.levelTone(overview.level).foreground)
                .frame(maxWidth: 280)
                .accessibilityLabel(overview.scoreAccessibilityLabel)

                HStack(spacing: SymairaSpacing.xSmall) {
                    SymairaIconView(Self.levelIcon(overview.level), size: 14)
                        .foregroundStyle(Self.levelTone(overview.level).foreground)
                    Text(String(format: L("%@ level"), overview.levelDisplay))
                        .symairaText(.callout, respectsForeground: false)
                        .foregroundStyle(Self.levelTone(overview.level).foreground)
                }
                .accessibilityElement(children: .combine)
                .accessibilityLabel(String(format: L("%@ risk level"), overview.levelDisplay))
            }
            Text(overview.summary.isEmpty ? L("No footprint summary available.") : overview.summary)
                .symairaText(.secondary)
                .frame(maxWidth: SymairaMetrics.proseMeasure, alignment: .leading)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .symairaCard()
        .topoProtected(hill: true)
    }

    static func levelTone(_ level: String) -> SymairaTone {
        switch level.lowercased() {
        case "critical": return .critical
        case "high": return .critical
        case "medium": return .warning
        case "low": return .positive
        default: return .neutral
        }
    }

    static func levelIcon(_ level: String) -> SymairaIcon {
        switch level.lowercased() {
        case "critical", "high": return .shieldAlert
        case "medium": return .warning
        case "low": return .shieldCheck
        default: return .info
        }
    }

    // MARK: - Top Risks

    private var topRisksCard: some View {
        VStack(alignment: .leading, spacing: SymairaSpacing.small) {
            Text(L("Top Risks"))
                .symairaText(.subheading)
            if vm.topRisks.isEmpty {
                Text(L("No top risks reported."))
                    .symairaText(.caption)
            } else {
                ForEach(Array(vm.topRisks.enumerated()), id: \.offset) { _, risk in
                    Label(risk, symairaIcon: .warning, size: 12)
                        .foregroundStyle(SymairaTone.warning.foreground)
                        .symairaText(.callout, respectsForeground: false)
                        .frame(maxWidth: SymairaMetrics.proseMeasure, alignment: .leading)
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .symairaCard()
        .topoProtected(hill: true)
    }

    // MARK: - Profiles

    private var profilesCard: some View {
        VStack(alignment: .leading, spacing: SymairaSpacing.small) {
            HStack(spacing: SymairaSpacing.small) {
                Text(L("Active Footprint"))
                    .symairaText(.subheading)
                Spacer()
                Picker(L("Sort Profiles"), selection: $vm.profileSort) {
                    ForEach(FootprintViewModel.ProfileSort.allCases) { sort in
                        Text(sort.label).tag(sort)
                    }
                }
                .pickerStyle(.menu)
                .labelsHidden()
                .accessibilityLabel(L("Sort Profiles"))
            }
            categoryFilter
            if vm.profileGroups.isEmpty {
                Text(vm.categories.isEmpty
                     ? L("No footprint profiles in the inventory.")
                     : L("No profiles in this category."))
                    .symairaText(.caption)
            } else {
                ForEach(vm.profileGroups) { group in
                    VStack(alignment: .leading, spacing: SymairaSpacing.xSmall) {
                        Text(group.category)
                            .symairaText(.bodyEmphasized)
                        ForEach(group.profiles) { profile in
                            profileRow(profile)
                            if profile.id != group.profiles.last?.id {
                                SymairaFormDivider()
                            }
                        }
                    }
                    if group.id != vm.profileGroups.last?.id {
                        SymairaFormDivider()
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .symairaCard()
        .topoProtected(hill: true)
    }

    @ViewBuilder
    private var categoryFilter: some View {
        if vm.categories.isEmpty {
            EmptyView()
        } else if vm.categories.count <= 4 {
            SymairaSegmentedControl(
                L("Category"),
                selection: Binding(
                    get: { vm.selectedCategory ?? "" },
                    set: { vm.selectedCategory = $0.isEmpty ? nil : $0 }
                ),
                options: [(value: "", label: L("All"))]
                    + vm.categories.map { (value: $0, label: $0) }
            )
        } else {
            Picker(L("Category"), selection: $vm.selectedCategory) {
                Text(L("All Categories")).tag(String?.none)
                ForEach(vm.categories, id: \.self) { category in
                    Text(category).tag(String?.some(category))
                }
            }
            .pickerStyle(.menu)
            .accessibilityLabel(L("Category"))
        }
    }

    private func profileRow(_ profile: FootprintProfile) -> some View {
        HStack(spacing: SymairaSpacing.medium) {
            VStack(alignment: .leading, spacing: 2) {
                Text(profile.platform)
                    .symairaText(.callout)
                Text(profile.username)
                    .symairaText(.caption)
            }
            Spacer()
            SymairaBadge(profile.state, tone: profile.isActive ? .warning : .positive, icon: profile.isActive ? .info : .success)
            // Earlier releases stored any text here, for example a file: address.
            if let url = URL(string: profile.url), ["https", "http"].contains(url.scheme?.lowercased()) {
                Link(L("Open Profile"), destination: url)
                    .symairaText(.caption)
                    .lineLimit(1)
            }
        }
        .padding(.vertical, 4)
        .accessibilityElement(children: .combine)
        .accessibilityLabel(String(
            format: L("%@, %@, %@, %@"), profile.platform, profile.username, profile.category, profile.state))
    }

    // MARK: - Timeline

    private var timelineCard: some View {
        VStack(alignment: .leading, spacing: SymairaSpacing.small) {
            Text(L("Exposure Timeline"))
                .symairaText(.subheading)
            timelineFilter
            if vm.filteredTimeline.isEmpty {
                Text(vm.timelineTypes.isEmpty
                     ? L("No timeline events yet.")
                     : L("No timeline events of this type."))
                    .symairaText(.caption)
            } else {
                ForEach(vm.filteredTimeline) { event in
                    timelineRow(event)
                    if event.id != vm.filteredTimeline.last?.id {
                        SymairaFormDivider()
                    }
                }
            }
            if !vm.activityEvents.isEmpty {
                SymairaFormDivider()
                Text(L("Recent Activity"))
                    .symairaText(.bodyEmphasized)
                ForEach(vm.activityEvents) { event in
                    timelineRow(event)
                    if event.id != vm.activityEvents.last?.id {
                        SymairaFormDivider()
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .symairaCard()
        .topoProtected(hill: true)
    }

    @ViewBuilder
    private var timelineFilter: some View {
        if vm.timelineTypes.isEmpty {
            EmptyView()
        } else if vm.timelineTypes.count <= 4 {
            SymairaSegmentedControl(
                L("Event Type"),
                selection: Binding(
                    get: { vm.selectedTimelineType ?? "" },
                    set: { vm.selectedTimelineType = $0.isEmpty ? nil : $0 }
                ),
                options: [(value: "", label: L("All"))]
                    + vm.timelineTypes.map { (value: $0, label: $0) }
            )
        } else {
            Picker(L("Event Type"), selection: $vm.selectedTimelineType) {
                Text(L("All Types")).tag(String?.none)
                ForEach(vm.timelineTypes, id: \.self) { type in
                    Text(type).tag(String?.some(type))
                }
            }
            .pickerStyle(.menu)
            .accessibilityLabel(L("Event Type"))
        }
    }

    private func timelineRow(_ event: FootprintEvent) -> some View {
        HStack(alignment: .top, spacing: SymairaSpacing.small) {
            VStack(alignment: .leading, spacing: 2) {
                Text(event.title)
                    .symairaText(.callout)
                Text(event.type)
                    .symairaText(.caption)
            }
            Spacer()
            Text(event.timestampDate.formatted(.dateTime.year().month().day()))
                .symairaText(.caption)
                .monospacedDigit()
        }
        .padding(.vertical, 4)
        .accessibilityElement(children: .combine)
        .accessibilityLabel(String(
            format: L("%@, %@, %@"), event.title, event.type,
            event.timestampDate.formatted(.dateTime.year().month().day())))
    }

    // MARK: - Locations

    private var locationsCard: some View {
        VStack(alignment: .leading, spacing: SymairaSpacing.small) {
            Text(L("Location Exposures"))
                .symairaText(.subheading)
            if vm.locations.isEmpty {
                Text(L("No location exposures stored in the inventory."))
                    .symairaText(.caption)
            } else {
                locationMap
                ForEach(vm.locations) { location in
                    HStack(spacing: SymairaSpacing.small) {
                        SymairaIconView(location.isExact ? .pin : .info, size: 12)
                            .foregroundStyle(SymairaTone.warning.foreground)
                        Text(location.label)
                            .symairaText(.callout)
                        Spacer()
                        Text(location.isExact ? L("Exact location") : L("City only"))
                            .symairaText(.caption)
                    }
                    .accessibilityElement(children: .combine)
                    .accessibilityLabel(String(
                        format: L("%@, %@"), location.label,
                        location.isExact ? L("exact location") : L("city only")))
                    if location.id != vm.locations.last?.id {
                        SymairaFormDivider()
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .symairaCard()
        .topoProtected(hill: true)
    }

    /// Native MapKit map with only the stored inventory locations. Exact
    /// locations get a pin; city precision gets an approximate radius circle.
    private var locationMap: some View {
        Map(position: $cameraPosition) {
            ForEach(vm.locations) { location in
                let coordinate = CLLocationCoordinate2D(
                    latitude: location.latitude, longitude: location.longitude)
                if location.isExact {
                    Annotation(location.label, coordinate: coordinate) {
                        VStack(spacing: 2) {
                            SymairaIconView(.pin, size: 16)
                                .foregroundStyle(SymairaTokens.critical)
                            Text(location.label)
                                .symairaText(.caption)
                        }
                        .accessibilityLabel(String(format: L("%@, %@"),
                                                   location.label, L("exact location")))
                    }
                } else {
                    MapCircle(center: coordinate, radius: 8_000)
                        .foregroundStyle(SymairaTokens.warning.opacity(0.12))
                        .stroke(SymairaTokens.warning, lineWidth: 1)
                    Annotation(location.label, coordinate: coordinate) {
                        VStack(spacing: 2) {
                            SymairaIconView(.info, size: 16)
                                .foregroundStyle(SymairaTokens.warning)
                            Text(location.label)
                                .symairaText(.caption)
                        }
                        .accessibilityLabel(String(format: L("%@, %@"),
                                                   location.label, L("city only")))
                    }
                }
            }
        }
        .frame(height: 260)
        .clipShape(RoundedRectangle(cornerRadius: SymairaRadius.card, style: .continuous))
        .accessibilityLabel(L("Location Exposure Map"))
    }

    // MARK: - Plan

    private var planCard: some View {
        VStack(alignment: .leading, spacing: SymairaSpacing.small) {
            Text(L("Action Plan"))
                .symairaText(.subheading)
            if vm.planItems.isEmpty {
                Text(L("No action plan items yet."))
                    .symairaText(.caption)
            } else {
                ForEach(vm.planItems) { item in
                    VStack(alignment: .leading, spacing: 2) {
                        Toggle(isOn: Binding(
                            get: { item.done },
                            set: { _ in vm.togglePlanItem(item.id) }
                        )) {
                            Text(item.text)
                                .symairaText(.callout)
                        }
                        .toggleStyle(.checkbox)
                        .accessibilityLabel(item.text)
                        ForEach(item.links, id: \.self) { link in
                            if let url = URL(string: link) {
                                Link(link, destination: url)
                                    .symairaText(.caption)
                                    .lineLimit(1)
                            }
                        }
                    }
                    .padding(.vertical, 4)
                    if item.id != vm.planItems.last?.id {
                        SymairaFormDivider()
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .symairaCard()
        .topoProtected(hill: true)
    }

    // MARK: - Export

    private func exportReport() {
        exportError = nil
        let panel = NSSavePanel()
        panel.nameFieldStringValue = "footprint-report.html"
        panel.allowedContentTypes = [.html]
        panel.canCreateDirectories = true
        guard panel.runModal() == .OK, let url = panel.url else { return }
        do {
            try vm.exportReport(to: url)
        } catch {
            exportError = String(format: L("Could not save the report: %@"), error.localizedDescription)
        }
    }
}
