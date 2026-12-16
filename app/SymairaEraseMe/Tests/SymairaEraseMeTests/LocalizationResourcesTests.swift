import Foundation
import XCTest
@testable import SymairaEraseMe

/// #1443: native SwiftPM's `Bundle.module` for the executable target never
/// looks in Contents/Resources and traps at launch of the packaged app.
final class LocalizationResourcesTests: XCTestCase {
    func testPackagedBundleIsNilWithoutShippedBundle() throws {
        let empty = FileManager.default.temporaryDirectory
            .appendingPathComponent(UUID().uuidString, isDirectory: true)
        try FileManager.default.createDirectory(at: empty, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: empty) }

        XCTAssertNil(LocalizationResources.packagedBundle(in: empty))
        XCTAssertNil(LocalizationResources.packagedBundle(in: nil))
    }

    /// The staged app must resolve its resources from Contents/Resources and
    /// ship compiled German tables, not a raw `.xcstrings` catalog.
    func testStagedAppShipsResolvableGermanStrings() throws {
        guard let app = ProcessInfo.processInfo.environment["SYMERASEME_RUST_TEST_APP_BUNDLE"] else {
            throw XCTSkip("Set SYMERASEME_RUST_TEST_APP_BUNDLE to the staged app")
        }
        let resources = URL(fileURLWithPath: app).appendingPathComponent("Contents/Resources")
        let bundle = try XCTUnwrap(LocalizationResources.packagedBundle(in: resources))
        let german = try XCTUnwrap(bundle.path(forResource: "de", ofType: "lproj").flatMap(Bundle.init(path:)))
        XCTAssertEqual(german.localizedString(forKey: "New Campaign", value: nil, table: nil), "Neue Kampagne")
    }
}
