import AppKit
import ApplicationServices
import SwiftUI
import SymairaTheme
import XCTest
@testable import SymairaEraseMe

/// Native geometry is independent from permission-gated accessibility actions.
final class NativeChromeTests: XCTestCase {
    @MainActor
    func testSharedToolbarGeometryInRealWindowHost() async throws {
        try await verifyNativeWindow(checkAccessibility: false)
    }

    @MainActor
    func testNativeAccessibilityNavigationActions() async throws {
        guard AXIsProcessTrusted() else {
            throw XCTSkip("Native SwiftUI accessibility actions require an AX-authorized test host")
        }
        try await verifyNativeWindow(checkAccessibility: true)
    }

    @MainActor
    private func verifyNativeWindow(checkAccessibility: Bool) async throws {
        try skipWithoutRealGPU()
        _ = NSApplication.shared
        let previousPolicy = NSApp.activationPolicy()
        NSApp.setActivationPolicy(.regular)
        defer { NSApp.setActivationPolicy(previousPolicy) }
        let previousHost = MCPClient.configuredHost
        let previousPort = MCPClient.configuredPort
        let previousDataDir = MCPClient.configuredDataDir
        MCPClient.configuredHost = "127.0.0.1"
        MCPClient.configuredPort = 9
        MCPClient.configuredDataDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("eraseme-chrome-no-credentials").path
        defer {
            MCPClient.configuredHost = previousHost
            MCPClient.configuredPort = previousPort
            MCPClient.configuredDataDir = previousDataDir
        }
        let suite = TestDefaultsSuite("com.symaira.eraseme.chrome")
        let defaults = suite.defaults
        defer { suite.remove() }
        let manager = ServerManager(
            resourceURL: nil, executableURL: nil, apiKeyStore: TestAPIKeyStore(), defaults: defaults)
        // The manager publishes its own address on init; re-pin the unused port.
        MCPClient.configuredHost = "127.0.0.1"
        MCPClient.configuredPort = 9
        let root = ContentView().environmentObject(manager).defaultAppStorage(defaults)
        let window = NSWindow(contentViewController: NSHostingController(rootView: root))
        window.title = "Symaira EraseMe"
        window.styleMask = [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView]
        window.titleVisibility = .visible
        window.titlebarAppearsTransparent = true
        window.toolbarStyle = .unified
        window.setContentSize(NSSize(width: 1080, height: 760))
        window.isReleasedWhenClosed = false
        window.makeKeyAndOrderFront(nil)
        defer { window.close() }
        try await Task.sleep(for: .milliseconds(250))
        window.contentView?.layoutSubtreeIfNeeded()

        let toolbar = try XCTUnwrap(window.toolbar, "The real native window must own the toolbar")
        XCTAssertEqual(toolbar.items.count, 2, "Exactly one sidebar toggle and one settings menu")
        XCTAssertEqual(toolbar.items.last?.label, symairaThemeString("settings.title", "Settings"))
        let toggle = try XCTUnwrap(toolbar.items.first?.view)
        let gear = try XCTUnwrap(toolbar.items.last?.view)
        // macOS 26 sizes toolbar items to their symbol width (sidebar.left > gearshape); only the row height is shared.
        XCTAssertEqual(toggle.frame.height, gear.frame.height, "Shared native controls share the toolbar row height")
        for control in [toggle, gear] {
            XCTAssertGreaterThanOrEqual(control.frame.width, 28)
            XCTAssertGreaterThanOrEqual(control.frame.height, 28)
        }
        XCTAssertEqual(window.toolbarStyle, .unified)
        XCTAssertEqual(window.titleVisibility, .visible)
        XCTAssertFalse(manager.isRunning)
        try await verifyNewCampaignForm(in: window)
        guard checkAccessibility else { return }
        try await verifyNavigation(in: window)
        XCTAssertFalse(manager.isRunning)
    }

    /// The command opens the Campaigns page and its form in one step, also when
    /// that page did not exist before (⌘N and the first steps on the dashboard).
    @MainActor
    private func verifyNewCampaignForm(in window: NSWindow) async throws {
        let commands = AppCommandCenter.shared
        commands.destination = .dashboard  // the tests share this object
        try await Task.sleep(for: .milliseconds(100))
        commands.newCampaign()
        for _ in 0..<30 where window.attachedSheet == nil { try await Task.sleep(for: .milliseconds(100)) }
        XCTAssertNotNil(window.attachedSheet, "New Campaign opened the page without its form")
        commands.showsNewCampaign = false
        for _ in 0..<30 where window.attachedSheet != nil { try await Task.sleep(for: .milliseconds(100)) }
        XCTAssertNil(window.attachedSheet)
        commands.destination = .dashboard
    }

    @MainActor
    private func verifyNavigation(in window: NSWindow) async throws {
        // SwiftUI builds its accessibility tree only for an assistive client; AX trust alone is not enough.
        let restoreAccessibility = enableEnhancedAccessibility()
        defer { restoreAccessibility() }
        try await Task.sleep(for: .milliseconds(300))
        var nodes = elements(window)
        for identifier in ["symaira-sidebar-toggle", "symaira-settings-button"] {
            XCTAssertEqual(nodes.filter { text($0, "accessibilityIdentifier") == identifier }.count, 1, identifier)
        }
        XCTAssertFalse(nodes.contains { text($0, "accessibilityIdentifier") == "eraseme-nav-Settings" })
        var firstRefreshY: CGFloat?
        var firstFailureY: CGFloat?
        let retry = symairaThemeString("common.retry", "Retry")
        for item in ContentView.NavItem.sidebarItems {
            try press(identifier: "eraseme-nav-\(item.id)", in: window)
            try await Task.sleep(for: .milliseconds(100))
            nodes = elements(window)
            XCTAssertTrue(nodes.contains { text($0, "accessibilityIdentifier") == "symaira-settings-button" })
            XCTAssertTrue(nodes.contains { text($0, "accessibilityIdentifier") == "eraseme-content-\(item.id)" })
            // The page heading must sit fully below the toolbar, not under it (#1255 Requests regression).
            let visible = window.convertToScreen(window.contentLayoutRect)
            let headings = nodes.compactMap { $0 as? NSAccessibilityElementProtocol }.filter {
                let node = $0 as! NSObject
                // `SymairaPage` marks its title as a header; macOS may report it as heading or static text.
                let role = text(node, "accessibilityRole")
                return (role == NSAccessibility.Role.staticText.rawValue || role == "AXHeading")
                    && (text(node, "accessibilityValue") ?? text(node, "accessibilityLabel")) == L(item.rawValue)
                    && $0.accessibilityFrame().minX > visible.minX + 200
            }
            XCTAssertFalse(headings.isEmpty, "Missing heading \(L(item.rawValue))")
            // Every page shares one header: the refresh button sits at the same height everywhere.
            let refresh = nodes.compactMap { $0 as? NSAccessibilityElementProtocol }.first {
                text($0 as! NSObject, "accessibilityLabel") == String(format: L("Refresh %@"), L(item.rawValue))
            }
            let refreshY = try XCTUnwrap(refresh, "Missing refresh on \(item.rawValue)").accessibilityFrame().midY
            // Every page starts its content zone at the same height: the failure state proves it here.
            var failure: NSAccessibilityElementProtocol?
            for _ in 0..<30 where failure == nil {
                // `SymairaPageState` renders a failed load as a notice with the shared Retry action.
                // The state frame's identifier can shadow the button's own, so the role and label match too.
                failure = elements(window).compactMap { $0 as? NSAccessibilityElementProtocol }.first {
                    let node = $0 as! NSObject
                    return text(node, "accessibilityIdentifier") == "symaira.page.retry"
                        || (text(node, "accessibilityRole") == NSAccessibility.Role.button.rawValue
                            && [text(node, "accessibilityLabel"), text(node, "accessibilityTitle")].contains(retry))
                }
                if failure == nil { try await Task.sleep(for: .milliseconds(100)) }
            }
            let failureY = try XCTUnwrap(failure, "No failure state on \(item.rawValue)").accessibilityFrame().maxY
            if let first = firstFailureY {
                XCTAssertEqual(failureY, first, accuracy: 0.5, "Content zone starts lower on \(item.rawValue)")
            } else {
                firstFailureY = failureY
            }
            if let first = firstRefreshY {
                XCTAssertEqual(refreshY, first, accuracy: 0.5, "Refresh misaligned on \(item.rawValue)")
            } else {
                firstRefreshY = refreshY
            }
            for heading in headings {
                XCTAssertLessThanOrEqual(heading.accessibilityFrame().maxY, visible.maxY, "Clipped heading \(item.rawValue)")
            }
        }
        for _ in 0..<2 {
            try press(identifier: "symaira-sidebar-toggle", in: window)
            try await Task.sleep(for: .milliseconds(100))
        }
    }
}

/// In-process accessibility helpers. SwiftUI builds its tree only for an assistive
/// client, so callers enable the enhanced UI attribute first (AX-trusted hosts only).
extension XCTestCase {
    @MainActor
    func enableEnhancedAccessibility() -> () -> Void {
        let selector = NSSelectorFromString("accessibilitySetEnhancedUserInterfaceAttribute:")
        _ = NSApp.perform(selector, with: NSNumber(value: true))
        return { _ = NSApp.perform(selector, with: NSNumber(value: false)) }
    }

    /// SymairaTheme's shared labels follow the system language (#1298). Resolve them
    /// from its resource bundle exactly like the component does, so a German host
    /// expects "Einstellungen" instead of failing on the English text.
    func symairaThemeString(_ key: String, _ english: String) -> String {
        let directory = Bundle(for: NativeChromeTests.self).bundleURL.deletingLastPathComponent()
        let names = (try? FileManager.default.contentsOfDirectory(atPath: directory.path)) ?? []
        guard let name = names.first(where: { $0.hasSuffix("_SymairaTheme.bundle") }),
              let bundle = Bundle(url: directory.appendingPathComponent(name))
        else { return english }
        return bundle.localizedString(forKey: key, value: english, table: nil)
    }

    @MainActor
    func text(_ object: NSObject, _ name: String) -> String? {
        let selector = NSSelectorFromString(name)
        guard object.responds(to: selector) else { return nil }
        return object.perform(selector)?.takeUnretainedValue() as? String
    }

    @MainActor
    func elements(_ root: NSObject) -> [NSObject] {
        var seen = Set<ObjectIdentifier>()
        func walk(_ node: NSObject) -> [NSObject] {
            guard seen.insert(ObjectIdentifier(node)).inserted else { return [] }
            // AppKit's toolbar viewer mirrors the hosted SwiftUI control's identifier but cannot press it.
            if let viewer = NSClassFromString("NSToolbarItemViewer"), node.isKind(of: viewer) { return [] }
            let selector = NSSelectorFromString("accessibilityChildren")
            var children = node.responds(to: selector)
                ? node.perform(selector)?.takeUnretainedValue() as? [NSObject] ?? [] : []
            if let window = node as? NSWindow {
                if let content = window.contentView { children.append(content) }
                children += window.toolbar?.items.compactMap(\.view) ?? []
            }
            if let view = node as? NSView { children += view.subviews }
            return [node] + children.flatMap(walk)
        }
        return walk(root)
    }

    @MainActor
    func press(identifier: String, in window: NSWindow) throws {
        try press(in: window, "Missing native action \(identifier)") { text($0, "accessibilityIdentifier") == identifier }
    }

    @MainActor
    func press(in window: NSWindow, _ message: String, where matches: (NSObject) -> Bool) throws {
        let selector = NSSelectorFromString("accessibilityPerformPress")
        let target = try XCTUnwrap(elements(window).first { matches($0) && $0.responds(to: selector) }, message)
        typealias Action = @convention(c) (AnyObject, Selector) -> Bool
        let action = unsafeBitCast(target.method(for: selector), to: Action.self)
        XCTAssertTrue(action(target, selector), message)
    }
}
