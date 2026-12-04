import XCTest
@testable import SymairaEraseMe

/// Regression tests for #624: the Data Directory placeholder must not drift
/// from the backend default (~/.local/share/symeraseme), and the Calendar
/// escalation row must render human-readable category labels instead of raw
/// backend identifiers.
final class Issue624RegressionTests: XCTestCase {

    func testDefaultDataDirMatchesBackendDefault() {
        XCTAssertEqual(
            ServerManager.defaultDataDir,
            "~/.local/share/symeraseme",
            "Go config data_dir default must stay aligned with the app contract"
        )
    }

    func testDataDirectoryPlaceholderContainsDefaultPath() {
        let placeholder = "Default (\(ServerManager.defaultDataDir))"
        XCTAssertTrue(
            placeholder.contains("~/.local/share/symeraseme"),
            "placeholder must surface the backend default data directory"
        )
    }

    func testEscalationKnownIdentifiersMapToDisplayLabels() {
        XCTAssertEqual(CalendarView.escalationLabel(for: "dpa_pending"), L("DPA pending"))
        XCTAssertEqual(CalendarView.escalationLabel(for: "reminder"), L("Reminder"))
        XCTAssertEqual(CalendarView.escalationLabel(for: "none"), L("No escalation"))
        XCTAssertEqual(CalendarView.escalationLabel(for: ""), L("No escalation"))
    }

    func testEscalationUnknownIdentifiersFallBackToRawKey() {
        XCTAssertEqual(CalendarView.escalationLabel(for: "mystery_category"), "mystery_category")
    }
}
