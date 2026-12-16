import XCTest
@testable import SymairaEraseMe

/// #1456: alert list state switching, sorting, empty states and the
/// resolve/reopen round-trip that updates the list without a manual refresh.
@MainActor
final class AlertsViewModelTests: XCTestCase {
    private func jsonAlert(
        id: String,
        risk: String = "high",
        state: String = "unresolved",
        discoveredAt: Int = 100,
        domain: String = "example.com",
        address: String = "user@example.com",
        steps: String = "[]"
    ) -> String {
        """
        {"id":"\(id)","asset_id":"\(id)-asset","address":"\(address)",
         "breach":"\(id) Breach","domain":"\(domain)","breach_date":"2026-01-02",
         "classes":["Email addresses","Passwords"],"password_risk":"plain-text",
         "records":42,"description":"Description of \(id).","sources":["XposedOrNot"],
         "risk":"\(risk)","state":"\(state)","discovered_at":\(discoveredAt),
         "steps":\(steps),"ready_to_resolve":false}
        """
    }

    private func decodeList(
        alerts: [String], unresolved: Int, resolved: Int
    ) throws -> AlertsListResponse {
        let json = """
        {"alerts":[\(alerts.joined(separator: ","))],
         "unresolved":\(unresolved),"resolved":\(resolved)}
        """
        return try JSONDecoder().decode(AlertsListResponse.self, from: Data(json.utf8))
    }

    private func viewModel(
        list: AlertsListResponse,
        update: @escaping AlertsViewModel.Updater = { _ in
            throw MCPClientError.invalidResponse("unused")
        }
    ) -> AlertsViewModel {
        AlertsViewModel(loadList: { list }, loadDetail: { id in
            throw MCPClientError.invalidResponse("not found: \(id)")
        }, update: update)
    }

    func testDecodesAlertAndUnknownServiceWording() throws {
        let list = try decodeList(
            alerts: [jsonAlert(id: "a1", risk: "high", domain: "")],
            unresolved: 1, resolved: 0)
        let alert = try XCTUnwrap(list.alerts.first)
        XCTAssertEqual(alert.riskDisplay, L("High risk"))
        XCTAssertEqual(alert.serviceDisplay, L("unknown"))
        XCTAssertEqual(alert.classes, ["Email addresses", "Passwords"])
        XCTAssertTrue(alert.accessibilitySummary.contains(L("High risk")))
        XCTAssertTrue(alert.accessibilitySummary.contains("a1 Breach"))
        XCTAssertEqual(alert.discoveredDate, Date(timeIntervalSince1970: 100))
    }

    func testStateSwitchUsesLocalDataAndCountsDescribeWholeStore() async throws {
        let list = try decodeList(alerts: [
            jsonAlert(id: "a1", risk: "high", state: "unresolved", discoveredAt: 100),
            jsonAlert(id: "a2", risk: "low", state: "unresolved", discoveredAt: 300),
            jsonAlert(id: "a3", risk: "medium", state: "resolved", discoveredAt: 200),
        ], unresolved: 2, resolved: 1)
        let vm = viewModel(list: list)
        await vm.refresh()

        XCTAssertEqual(vm.unresolvedCount, 2)
        XCTAssertEqual(vm.resolvedCount, 1)
        XCTAssertEqual(vm.stateFilter, AlertsViewModel.unresolvedFilter)
        XCTAssertEqual(vm.displayedAlerts.map(\.id), ["a1", "a2"])

        vm.stateFilter = AlertsViewModel.resolvedFilter
        XCTAssertEqual(vm.displayedAlerts.map(\.id), ["a3"])
        XCTAssertEqual(vm.unresolvedCount, 2)
        XCTAssertEqual(vm.resolvedCount, 1)
    }

    func testRiskSortPutsHighFirstThenNewestAndDateSortIsNewestFirst() async throws {
        let list = try decodeList(alerts: [
            jsonAlert(id: "medium", risk: "medium", discoveredAt: 500),
            jsonAlert(id: "highOld", risk: "high", discoveredAt: 100),
            jsonAlert(id: "highNew", risk: "high", discoveredAt: 300),
            jsonAlert(id: "low", risk: "low", discoveredAt: 999),
        ], unresolved: 4, resolved: 0)
        let vm = viewModel(list: list)
        await vm.refresh()

        vm.sort = AlertsViewModel.riskSort
        XCTAssertEqual(vm.displayedAlerts.map(\.id), ["highNew", "highOld", "medium", "low"])

        vm.sort = AlertsViewModel.dateSort
        XCTAssertEqual(vm.displayedAlerts.map(\.id), ["low", "medium", "highNew", "highOld"])
    }

    func testEmptyStateWhenNoAlertsAndWhenCurrentTabIsEmpty() async throws {
        let emptyVM = viewModel(list: try decodeList(alerts: [], unresolved: 0, resolved: 0))
        await emptyVM.refresh()
        XCTAssertTrue(emptyVM.isEmpty)
        XCTAssertEqual(emptyVM.emptyTitle, L("No Breach Alerts"))
        XCTAssertEqual(emptyVM.emptyMessage, L("Enable breach monitoring in Settings to check your addresses for known data breaches."))

        let onlyResolved = viewModel(list: try decodeList(
            alerts: [jsonAlert(id: "r1", state: "resolved")], unresolved: 0, resolved: 1))
        await onlyResolved.refresh()
        XCTAssertFalse(onlyResolved.isEmpty)
        XCTAssertEqual(onlyResolved.displayedAlerts, [])
        XCTAssertEqual(onlyResolved.emptyTitle, L("No Unresolved Alerts"))
    }

    func testResolveAndReopenRoundTripUpdatesListAndCountsWithoutRefresh() async throws {
        let initial = try decodeList(alerts: [
            jsonAlert(id: "a1", risk: "high", state: "unresolved", discoveredAt: 100),
            jsonAlert(id: "a2", risk: "low", state: "unresolved", discoveredAt: 200),
        ], unresolved: 2, resolved: 0)
        var current = initial
        var payloads: [ToolArguments] = []
        let vm = AlertsViewModel(
            loadList: { current },
            loadDetail: { id in
                try XCTUnwrap(current.alerts.first { $0.id == id })
            },
            update: { payload in
                payloads.append(payload)
                let action = payload["action"] as? String ?? ""
                let id = payload["id"] as? String ?? ""
                guard let index = current.alerts.firstIndex(where: { $0.id == id }) else {
                    throw MCPClientError.invalidResponse("missing alert")
                }
                let old = current.alerts[index]
                let newState = action == "resolve" ? "resolved" : (action == "reopen" ? "unresolved" : old.state)
                let updated = BreachAlert(
                    id: old.id, assetId: old.assetId, address: old.address, breach: old.breach,
                    domain: old.domain, breachDate: old.breachDate, classes: old.classes,
                    passwordRisk: old.passwordRisk, records: old.records, description: old.description,
                    sources: old.sources, risk: old.risk, state: newState,
                    discoveredAt: old.discoveredAt, resolvedAt: newState == "resolved" ? 1234 : nil,
                    steps: old.steps, readyToResolve: false)
                var alerts = current.alerts
                alerts[index] = updated
                let unresolved = alerts.filter(\.isUnresolved).count
                current = AlertsListResponse(
                    alerts: alerts, unresolved: unresolved, resolved: alerts.count - unresolved)
                return updated
            })
        await vm.refresh()
        await vm.openDetail(id: "a1")
        let first = try XCTUnwrap(vm.displayedAlerts.first)

        await vm.resolve(first)
        let resolvePayload = try XCTUnwrap(payloads.first)
        XCTAssertEqual(resolvePayload["action"] as? String, "resolve")
        XCTAssertEqual(resolvePayload["id"] as? String, "a1")
        XCTAssertEqual(resolvePayload["confirm"] as? Bool, true)
        XCTAssertEqual(vm.unresolvedCount, 1)
        XCTAssertEqual(vm.resolvedCount, 1)
        XCTAssertEqual(vm.displayedAlerts.map(\.id), ["a2"])
        XCTAssertEqual(vm.detail?.state, "resolved")

        vm.stateFilter = AlertsViewModel.resolvedFilter
        XCTAssertEqual(vm.displayedAlerts.map(\.id), ["a1"])

        let resolved = try XCTUnwrap(vm.displayedAlerts.first)
        await vm.reopen(resolved)
        let reopenPayload = try XCTUnwrap(payloads.last)
        XCTAssertEqual(reopenPayload["action"] as? String, "reopen")
        XCTAssertEqual(reopenPayload["confirm"] as? Bool, true)
        XCTAssertEqual(vm.unresolvedCount, 2)
        XCTAssertEqual(vm.resolvedCount, 0)
        XCTAssertEqual(vm.displayedAlerts, [])

        vm.stateFilter = AlertsViewModel.unresolvedFilter
        XCTAssertEqual(Set(vm.displayedAlerts.map(\.id)), ["a1", "a2"])
    }

    func testCreateTasksSendsConfirmedActionAndShowsNotice() async throws {
        let alert = try XCTUnwrap(try decodeList(
            alerts: [jsonAlert(id: "a1")], unresolved: 1, resolved: 0).alerts.first)
        var received: ToolArguments?
        let vm = AlertsViewModel(
            loadList: { AlertsListResponse(alerts: [alert], unresolved: 1, resolved: 0) },
            loadDetail: { _ in alert },
            update: { payload in
                received = payload
                return alert
            })
        await vm.refresh()
        await vm.createTasks(alert)
        XCTAssertEqual(received?["action"] as? String, "create_tasks")
        XCTAssertEqual(received?["confirm"] as? Bool, true)
        XCTAssertEqual(vm.actionNotice, L("Remediation tasks created."))
    }

    func testUpdateFailureKeepsListAndReportsActionError() async throws {
        let alert = try XCTUnwrap(try decodeList(
            alerts: [jsonAlert(id: "a1")], unresolved: 1, resolved: 0).alerts.first)
        let vm = AlertsViewModel(
            loadList: { AlertsListResponse(alerts: [alert], unresolved: 1, resolved: 0) },
            loadDetail: { _ in alert },
            update: { _ in throw MCPClientError.toolCallFailed("denied") })
        await vm.refresh()
        await vm.resolve(alert)
        XCTAssertNotNil(vm.actionError)
        XCTAssertEqual(vm.unresolvedCount, 1)
        XCTAssertEqual(vm.displayedAlerts.map(\.id), ["a1"])
    }
}
