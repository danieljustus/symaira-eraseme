import Foundation
import SymairaUpdateCheck
import XCTest
@testable import SymairaEraseMe

/// Serves one GitHub "latest release" document; never touches the network.
private struct LatestReleaseStub: UpdateHTTPClient {
    let body: Data

    func data(for request: URLRequest) async throws -> (Data, URLResponse) {
        let response = HTTPURLResponse(
            url: request.url!, statusCode: 200, httpVersion: nil, headerFields: nil)!
        return (body, response)
    }
}

final class AppUpdateModelTests: XCTestCase {
    /// The asset names of a real release (v0.24.0) with the cosign files the
    /// release workflow now attaches.
    private static func release(_ version: String) -> ReleaseInfo {
        let names = [
            "checksums.txt", "sbom-checksums.txt", "Symaira-EraseMe-\(version)-macos.dmg",
            "symeraseme_\(version)_darwin_arm64.tar.gz", "symeraseme_\(version)_linux_amd64.tar.gz",
            "symeraseme_\(version)_checksums.txt.sig", "symeraseme_\(version)_checksums.txt.pem",
        ]
        return ReleaseInfo(
            tagName: "v\(version)",
            htmlURL: "https://github.com/danieljustus/symaira-eraseme/releases/tag/v\(version)",
            assets: names.map {
                Asset(name: $0, browserDownloadURL: "https://example.invalid/\($0)", size: 1)
            })
    }

    func testInstallAssetIsTheAppDMGNotTheCLIArchive() {
        let asset = AppUpdateModel.installAsset(in: Self.release("0.25.0"))
        XCTAssertEqual(asset?.name, "Symaira-EraseMe-0.25.0-macos.dmg")
        XCTAssertNil(AppUpdateModel.installAsset(in: ReleaseInfo(tagName: "v0.25.0", htmlURL: "", assets: [])))
    }

    func testCosignFileNamesMatchTheReleaseWorkflow() {
        // release.yml uploads symeraseme_${RELEASE_TAG#v}_checksums.txt.{sig,pem}.
        let config = AppUpdateModel.cosignConfig()
        XCTAssertEqual(config.signatureFileName(tag: "v0.25.0"), "symeraseme_0.25.0_checksums.txt.sig")
        XCTAssertEqual(config.certificateFileName(tag: "v0.25.0"), "symeraseme_0.25.0_checksums.txt.pem")
        XCTAssertTrue(config.identityRegexpOrDefault().contains("danieljustus/symaira-eraseme"))
        XCTAssertTrue(config.identityRegexpOrDefault().contains("release"))
    }

    @MainActor
    func testCheckShowsNewerReleaseAndSkipPersists() async throws {
        let suite = TestDefaultsSuite("com.symaira.eraseme.update-test")
        defer { suite.remove() }
        let cache = FileManager.default.temporaryDirectory
            .appendingPathComponent("symeraseme-update-test-\(UUID().uuidString)", isDirectory: true)
        defer { try? FileManager.default.removeItem(at: cache) }
        let latest = """
            {"tag_name":"v0.25.0","html_url":"https://github.com/danieljustus/symaira-eraseme/releases/tag/v0.25.0",
             "assets":[{"name":"Symaira-EraseMe-0.25.0-macos.dmg","browser_download_url":"https://example.invalid/a.dmg","size":1}]}
            """
        let model = AppUpdateModel(
            defaults: suite.defaults,
            checker: UpdateChecker(
                owner: "danieljustus", repo: "symaira-eraseme",
                client: LatestReleaseStub(body: Data(latest.utf8)), cacheDirectory: cache),
            bundlePath: "/Applications/Symaira EraseMe.app",
            currentVersion: "0.24.0")

        XCTAssertFalse(model.autoCheckEnabled, "Check on Launch must stay off until the user enables it")
        await model.checkForUpdates()
        guard case .available(let release) = model.status else {
            return XCTFail("expected an available update, got \(model.status)")
        }
        XCTAssertEqual(release.tagName, "v0.25.0")

        model.skip(release)
        XCTAssertEqual(model.status, .skipped(release))
        XCTAssertEqual(suite.defaults.string(forKey: AppUpdateModel.skippedTagKey), "v0.25.0")
    }

    @MainActor
    func testHomebrewCopyIsNeverReplacedInPlace() async {
        let suite = TestDefaultsSuite("com.symaira.eraseme.update-brew-test")
        defer { suite.remove() }
        let model = AppUpdateModel(
            defaults: suite.defaults,
            bundlePath: "/opt/homebrew/Caskroom/symaira-eraseme/0.24.0/Symaira EraseMe.app",
            currentVersion: "0.24.0")

        XCTAssertEqual(model.installMethod, .homebrew)
        XCTAssertFalse(model.selfUpdateSupported)
        await model.install(Self.release("0.25.0"))
        XCTAssertFalse(model.isInstalling)
        XCTAssertEqual(model.installError, model.selfUpdateBlockedNote)
        XCTAssertTrue(model.selfUpdateBlockedNote.contains("brew upgrade"))
    }

    @MainActor
    func testDevelopmentBuildDoesNotCheck() async {
        let suite = TestDefaultsSuite("com.symaira.eraseme.update-dev-test")
        defer { suite.remove() }
        let model = AppUpdateModel(defaults: suite.defaults, bundlePath: "/tmp/SymairaEraseMe", currentVersion: nil)
        await model.checkForUpdates()
        XCTAssertEqual(model.status, .unknown)
    }
}
