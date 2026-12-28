import AppKit
import SwiftUI
import XCTest
@testable import SymairaEraseMe

/// A table wider than its card hides its last columns behind a horizontal
/// scroll. That removed Execute from view twice (#1364).
final class TableWidthTests: XCTestCase {
    /// What the page leaves a card at the default 1200 pt window: 920 pt beside
    /// the sidebar, minus 24 pt page padding on each side.
    private let available = min(PageLayout.maxWidth, 920) - 48

    @MainActor
    func testCampaignsFitTheDefaultWindow() async throws {
        let campaign = """
        {"id":"q4-gdpr-letters","total":1135,"planned":113,"sent":0,"awaiting_ack":859,"awaiting_response":0,
         "confirmed":114,"rejected":49,"overdue":211,"by_status":{"SEND_FAILED":12}}
        """
        let campaigns = try JSONDecoder().decode([DashboardCampaign].self, from: Data("[\(campaign)]".utf8))
        try await assertFits(CampaignsTable(campaigns: campaigns, selection: .constant(nil)) { _ in })
    }

    @MainActor
    func testBrokersFitTheDefaultWindow() async throws {
        let broker = #"{"id":"a","name":"Advantage Sales & Marketing","category":"people_search","priority":"medium"}"#
        let brokers = try JSONDecoder().decode([Broker].self, from: Data("[\(broker)]".utf8))
        try await assertFits(
            BrokersTable(
                brokers: brokers, selection: .constant(nil), sortOrder: .constant([KeyPathComparator(\Broker.name)])
            ) { _ in })
    }

    @MainActor
    private func assertFits(_ view: some View, file: StaticString = #filePath, line: UInt = #line) async throws {
        try skipWithoutRealGPU()
        _ = NSApplication.shared
        let size = CGSize(width: available, height: 400)
        let host = NSHostingView(rootView: view)
        let window = NSWindow(
            contentRect: CGRect(origin: .zero, size: size), styleMask: [.borderless], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = host
        host.frame = CGRect(origin: .zero, size: size)
        defer { window.close() }
        host.layoutSubtreeIfNeeded()
        try await Task.sleep(for: .milliseconds(300))
        host.layoutSubtreeIfNeeded()
        let table = try XCTUnwrap(find(host), "no table in the view", file: file, line: line)
        let scroll = try XCTUnwrap(table.enclosingScrollView, file: file, line: line)
        let end = table.rect(ofColumn: table.numberOfColumns - 1).maxX
        XCTAssertLessThanOrEqual(
            end, scroll.contentSize.width, "\(table.numberOfColumns) columns need more than the card", file: file, line: line)
    }

    @MainActor
    private func find(_ view: NSView) -> NSTableView? {
        (view as? NSTableView) ?? view.subviews.lazy.compactMap(find).first
    }
}
