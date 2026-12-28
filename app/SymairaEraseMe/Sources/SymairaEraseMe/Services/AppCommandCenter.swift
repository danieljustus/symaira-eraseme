import SwiftUI

/// Product-owned command channel between the menu bar and the visible page.
/// The app has one window, so a shared instance keeps the commands simple and
/// avoids threading bindings through every view (#1412).
@MainActor
final class AppCommandCenter: ObservableObject {
    static let shared = AppCommandCenter()

    /// Destination selected through the Navigate menu (⌘1–⌘6).
    @Published var destination: ContentView.NavItem = .dashboard
    /// Incremented by the Refresh command; pages reload on change.
    @Published private(set) var refreshToken = 0
    /// The form for a new campaign on the Campaigns page. A state and not a
    /// signal: the page that shows it may only appear because of the command.
    @Published var showsNewCampaign = false

    private init() {}

    func refresh() { refreshToken += 1 }

    func newCampaign() {
        destination = .campaigns
        showsNewCampaign = true
    }
}
