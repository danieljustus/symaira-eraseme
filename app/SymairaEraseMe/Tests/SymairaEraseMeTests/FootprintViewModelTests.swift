import XCTest
import SymairaTheme
@testable import SymairaEraseMe

/// #1464: footprint sections render from a test MCP response, filters and
/// sorting work, the score carries text/icon/VoiceOver labels and the report
/// export writes the backend's redacted HTML.
@MainActor
final class FootprintViewModelTests: XCTestCase {
    private let fixtureJSON = """
    {"score":72,"level":"high","summary":"Several accounts need attention.",
     "top_risks":["Reused password","Public profile"],
     "profiles":[
       {"id":"p1","platform":"Instagram","category":"Social","username":"me",
        "url":"https://instagram.com/me","state":"active"},
       {"id":"p2","platform":"Reddit","category":"Forum","username":"me_r",
        "url":"https://reddit.com/u/me","state":"active"},
       {"id":"p3","platform":"Twitter","category":"Social","username":"me_t",
        "url":"https://x.com/me","state":"removed"}
     ],
     "activity":[
       {"id":"a1","type":"activity","title":"Profile scanned","timestamp":100},
       {"id":"a2","type":"activity","title":"Breach found","timestamp":300}
     ],
     "timeline":[
       {"id":"t1","type":"breach","title":"Breach 1","timestamp":200},
       {"id":"t2","type":"exposure","title":"Exposure 1","timestamp":400},
       {"id":"t3","type":"breach","title":"Breach 2","timestamp":300}
     ],
     "locations":[
       {"latitude":52.52,"longitude":13.405,"precision":"exact","label":"Berlin"},
       {"latitude":48.137,"longitude":11.575,"precision":"city","label":"Munich"}
     ],
     "plan":[
       {"id":"step1","text":"Change passwords",
        "links":["https://example.com/passwords"],"done":true},
       {"id":"step2","text":"Remove old profile","links":[],"done":false}
     ],
     "report_html":"<html><body>redacted report</body></html>"}
    """

    private func overview() throws -> FootprintOverview {
        try JSONDecoder().decode(FootprintOverview.self, from: Data(fixtureJSON.utf8))
    }

    private func viewModel(_ overview: FootprintOverview) -> FootprintViewModel {
        FootprintViewModel(loadOverview: { overview })
    }

    func testAllSectionsDecodeAndRenderFromOneResponse() async throws {
        let vm = viewModel(try overview())
        await vm.refresh()
        XCTAssertEqual(vm.state.errorMessage, nil)
        XCTAssertEqual(vm.score, 72)
        XCTAssertEqual(vm.levelDisplay, L("High"))
        XCTAssertEqual(vm.summary, "Several accounts need attention.")
        XCTAssertEqual(vm.topRisks, ["Reused password", "Public profile"])
        XCTAssertEqual(vm.categories, ["Forum", "Social"])
        XCTAssertEqual(vm.profileGroups.map(\.category), ["Forum", "Social"])
        XCTAssertEqual(vm.profileGroups[0].profiles.map(\.id), ["p2"])
        XCTAssertEqual(vm.profileGroups[1].profiles.map(\.id), ["p1", "p3"])
        XCTAssertEqual(vm.timelineTypes, ["breach", "exposure"])
        XCTAssertEqual(vm.filteredTimeline.map(\.id), ["t2", "t3", "t1"])
        XCTAssertEqual(vm.activityEvents.map(\.id), ["a2", "a1"])
        XCTAssertEqual(vm.locations.count, 2)
        XCTAssertEqual(vm.locations[0].id, "52.52,13.405,exact,Berlin")
        XCTAssertEqual(vm.planItems.map(\.id), ["step1", "step2"])
        XCTAssertEqual(vm.planItems[0].links, ["https://example.com/passwords"])
        XCTAssertEqual(vm.reportHtml, "<html><body>redacted report</body></html>")
        XCTAssertTrue(vm.hasReport)
    }

    func testCategoryChipsFilterAndProfileSorting() async throws {
        let vm = viewModel(try overview())
        await vm.refresh()

        vm.selectCategory("Social")
        XCTAssertEqual(vm.filteredProfiles.map(\.id), ["p1", "p3"])
        XCTAssertEqual(vm.profileGroups.map(\.category), ["Social"])

        vm.selectCategory(nil)
        vm.profileSort = .platform
        XCTAssertEqual(vm.filteredProfiles.map(\.id), ["p1", "p2", "p3"])
        vm.profileSort = .category
        XCTAssertEqual(vm.filteredProfiles.map(\.id), ["p2", "p1", "p3"])
        vm.profileSort = .state
        XCTAssertEqual(vm.filteredProfiles.map(\.id), ["p1", "p2", "p3"])
    }

    func testTimelineTypeFilterAndPlanChecklistAreLocal() async throws {
        let vm = viewModel(try overview())
        await vm.refresh()

        vm.selectTimelineType("breach")
        XCTAssertEqual(vm.filteredTimeline.map(\.id), ["t3", "t1"])
        vm.selectTimelineType(nil)
        XCTAssertEqual(vm.filteredTimeline.count, 3)

        XCTAssertEqual(vm.planItems.map(\.done), [true, false])
        vm.togglePlanItem("step1")
        vm.togglePlanItem("step2")
        XCTAssertEqual(vm.planItems.map(\.done), [false, true])
    }

    func testScoreAndLevelHaveTextIconAndVoiceOverLabels() throws {
        let model = try overview()
        XCTAssertEqual(model.scoreAccessibilityLabel,
                       String(format: L("Footprint score %d of 100, %@ level"), 72, L("High")))
        XCTAssertEqual(FootprintView.levelTone("high"), SymairaTone.critical)
        XCTAssertEqual(FootprintView.levelTone("critical"), SymairaTone.critical)
        XCTAssertEqual(FootprintView.levelTone("medium"), SymairaTone.warning)
        XCTAssertEqual(FootprintView.levelTone("low"), SymairaTone.positive)
        XCTAssertEqual(FootprintView.levelIcon("high"), SymairaIcon.shieldAlert)
        XCTAssertEqual(FootprintView.levelIcon("low"), SymairaIcon.shieldCheck)
        XCTAssertEqual(model.levelDisplay, L("High"))
    }

    func testLocationPrecisionIsPreserved() throws {
        let locations = try overview().locations
        XCTAssertTrue(locations[0].isExact)
        XCTAssertFalse(locations[1].isExact)
        XCTAssertEqual(locations[0].precision, "exact")
        XCTAssertEqual(locations[1].precision, "city")
    }

    func testEmptyOverviewRendersEverySectionAsEmpty() async throws {
        let json = """
        {"score":0,"level":"low","summary":"","top_risks":[],
         "profiles":[],"activity":[],"timeline":[],"locations":[],
         "plan":[],"report_html":""}
        """
        let empty = try JSONDecoder().decode(FootprintOverview.self, from: Data(json.utf8))
        let vm = viewModel(empty)
        await vm.refresh()
        XCTAssertEqual(vm.score, 0)
        XCTAssertEqual(vm.levelDisplay, L("Low"))
        XCTAssertEqual(vm.summary, "")
        XCTAssertTrue(vm.topRisks.isEmpty)
        XCTAssertTrue(vm.categories.isEmpty)
        XCTAssertTrue(vm.profileGroups.isEmpty)
        XCTAssertTrue(vm.timelineTypes.isEmpty)
        XCTAssertTrue(vm.filteredTimeline.isEmpty)
        XCTAssertTrue(vm.activityEvents.isEmpty)
        XCTAssertTrue(vm.locations.isEmpty)
        XCTAssertTrue(vm.planItems.isEmpty)
        XCTAssertFalse(vm.hasReport)
        XCTAssertEqual(empty.scoreAccessibilityLabel,
                       String(format: L("Footprint score %d of 100, %@ level"), 0, L("Low")))
    }

    func testExportReportWritesTheRedactedHTML() async throws {
        let vm = viewModel(try overview())
        await vm.refresh()
        let url = FileManager.default.temporaryDirectory
            .appendingPathComponent("footprint-\(UUID().uuidString).html")
        defer { try? FileManager.default.removeItem(at: url) }
        try vm.exportReport(to: url)
        let saved = try String(contentsOf: url, encoding: .utf8)
        XCTAssertEqual(saved, vm.reportHtml)
        XCTAssertTrue(saved.contains("redacted report"))
        let attributes = try FileManager.default.attributesOfItem(atPath: url.path)
        let permissions = attributes[.posixPermissions] as? NSNumber
        XCTAssertEqual(permissions?.intValue, 0o600)
    }

    func testFailedReportExportLeavesExistingReportUntouched() async throws {
        let vm = viewModel(try overview())
        await vm.refresh()
        let preserved = FileManager.default.temporaryDirectory
            .appendingPathComponent(String(repeating: "r", count: 250))
        defer { try? FileManager.default.removeItem(at: preserved) }
        XCTAssertTrue(FileManager.default.createFile(
            atPath: preserved.path, contents: Data("sentinel".utf8),
            attributes: [.posixPermissions: 0o600]))
        XCTAssertThrowsError(try vm.exportReport(to: preserved))
        XCTAssertEqual(try String(contentsOf: preserved, encoding: .utf8), "sentinel")
    }

    func testLoaderFailureShowsErrorStateWithoutContent() async {
        let vm = FootprintViewModel(loadOverview: { throw MCPClientError.serverUnreachable("offline") })
        await vm.refresh()
        XCTAssertNotNil(vm.errorMessage)
        XCTAssertNil(vm.overview)
        XCTAssertEqual(vm.score, 0)
        XCTAssertEqual(vm.reportHtml, "")
    }
}
