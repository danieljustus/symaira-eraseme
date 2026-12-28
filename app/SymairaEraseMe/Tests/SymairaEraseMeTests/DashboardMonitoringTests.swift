import XCTest
@testable import SymairaEraseMe

/// #1455: the dashboard breach monitoring card decodes the optional
/// `monitoring` summary and renders an off state instead of zero counts.
@MainActor
final class DashboardMonitoringTests: XCTestCase {
    private func dashboard(monitoring: String?) throws -> DashboardData {
        let field = monitoring.map { ",\"monitoring\":\($0)" } ?? ""
        let json = """
        {"campaigns":[],"total_requests":0,"planned":0,"sent":0,
         "awaiting_ack":0,"awaiting_response":0,"confirmed":0,"rejected":0,
         "overdue":0,"by_status":{},"broker_status":[],"recent_events":[],
         "generated_at":"2026-12-16T10:00:00+00:00"\(field)}
        """
        return try JSONDecoder().decode(DashboardData.self, from: Data(json.utf8))
    }

    private func viewModel(monitoring: String?) throws -> DashboardViewModel {
        let vm = DashboardViewModel()
        vm.state = .loaded(try dashboard(monitoring: monitoring))
        return vm
    }

    /// Monitoring needs the identity profile, the request figures do not: a
    /// profile that cannot be read used to replace the whole page by an error.
    func testAnUnreadableProfileHidesOnlyTheMonitoringPart() async throws {
        let data = try dashboard(monitoring: nil)
        let reason = MCPClientError.toolCallFailed("identity: profile corrupt")
        let vm = DashboardViewModel { arguments in
            if arguments["include_monitoring"] != nil { throw reason }
            return data
        }
        await vm.refresh()
        XCTAssertNotNil(vm.data)
        XCTAssertNil(vm.errorMessage)
        XCTAssertEqual(vm.monitoringError, reason.localizedDescription)

        let offline = DashboardViewModel { _ in throw reason }
        await offline.refresh()
        XCTAssertEqual(offline.errorMessage, reason.localizedDescription)
        XCTAssertNil(offline.monitoringError)
    }

    func testEnabledMonitoringCardShowsCountsByKindAndLastCheck() throws {
        let vm = try viewModel(monitoring: """
        {"enabled":true,"unresolved":3,"resolved":4,
         "by_kind":{"email":2,"username":1},"last_checked":1760000000}
        """)
        let card = vm.monitoringCard
        XCTAssertTrue(card.isEnabled)
        XCTAssertEqual(card.unresolved, 3)
        XCTAssertEqual(card.resolved, 4)
        XCTAssertEqual(card.emailAssets, 2)
        XCTAssertEqual(card.usernameAssets, 1)
        XCTAssertEqual(card.totalAssets, 3)
        XCTAssertEqual(card.lastChecked, 1760000000)
        XCTAssertEqual(card.lastCheckedDate, Date(timeIntervalSince1970: 1_760_000_000))
    }

    func testDisabledMonitoringIsAnOffStateWithoutZeroCounts() throws {
        let vm = try viewModel(monitoring: """
        {"enabled":false,"unresolved":0,"resolved":0,
         "by_kind":{"email":0,"username":0}}
        """)
        XCTAssertFalse(vm.monitoringCard.isEnabled)
        XCTAssertNil(vm.monitoringCard.lastCheckedDate)
        XCTAssertEqual(vm.monitoringCard.totalAssets, 0)
    }

    func testMissingMonitoringDecodesAsOffStateForOlderPayloads() throws {
        let data = try dashboard(monitoring: nil)
        XCTAssertNil(data.monitoring)
        let vm = DashboardViewModel()
        vm.state = .loaded(data)
        XCTAssertFalse(vm.monitoringCard.isEnabled)
        XCTAssertEqual(vm.monitoringCard.unresolved, 0)
    }

    func testMonitoringSummaryDecodesMissingByKindAsZero() throws {
        let json = """
        {"campaigns":[],"total_requests":0,"planned":0,"sent":0,
         "awaiting_ack":0,"awaiting_response":0,"confirmed":0,"rejected":0,
         "overdue":0,"broker_status":[],"recent_events":[],
         "generated_at":"2026-12-16T10:00:00+00:00",
         "monitoring":{"enabled":true,"unresolved":1,"resolved":0,"by_kind":{}}}
        """
        let data = try JSONDecoder().decode(DashboardData.self, from: Data(json.utf8))
        XCTAssertEqual(data.monitoring?.byKind.email, 0)
        XCTAssertEqual(data.monitoring?.byKind.username, 0)
        XCTAssertNil(data.monitoring?.lastChecked)
    }

    func testRefreshRequestsMonitoringSummary() async throws {
        let expected = try dashboard(monitoring: """
        {"enabled":true,"unresolved":3,"resolved":1,
         "by_kind":{"email":2,"username":1},"last_checked":1760000000}
        """)
        var requested: ToolArguments?
        let vm = DashboardViewModel(loadDashboard: { arguments in
            requested = arguments
            return expected
        })
        await vm.refresh()
        XCTAssertEqual(requested?["include_monitoring"] as? Bool, true)
        XCTAssertNil(vm.errorMessage)
        XCTAssertEqual(vm.monitoringCard.unresolved, 3)
        XCTAssertEqual(vm.monitoringCard.emailAssets, 2)
        XCTAssertEqual(vm.monitoringCard.usernameAssets, 1)
    }
}
