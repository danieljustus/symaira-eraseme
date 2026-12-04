import XCTest
@testable import SymairaEraseMe

/// #1414: calendar section headings read as dates instead of raw ISO week ids.
final class CalendarFormattingTests: XCTestCase {
    func testISOWeekIDBecomesADateRange() {
        let label = CalendarView.weekRangeLabel("2026-W31")
        XCTAssertFalse(label.contains("W"), label)
        XCTAssertTrue(label.contains("2026"), label)
        XCTAssertTrue(label.contains("–"), label)
    }

    func testUnparseableWeekIDIsReturnedUnchanged() {
        XCTAssertEqual(CalendarView.weekRangeLabel("not-a-week"), "not-a-week")
        XCTAssertEqual(CalendarView.weekRangeLabel("2026-W99"), "2026-W99")
    }
}
