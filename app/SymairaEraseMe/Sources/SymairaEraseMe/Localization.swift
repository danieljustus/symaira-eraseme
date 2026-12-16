import Foundation

/// Product-owned lookup (COPY-1). The English source text is the key; the
/// compiled `Localizable.xcstrings` in the product resource bundle supplies the
/// German translation for the system language.
///
/// Always pass literal English text, never an interpolated value: format
/// arguments belong in the key (`"Page %d of %d"`), so the catalog can match
/// the same sentence in both languages.
func L(_ key: String) -> String {
    NSLocalizedString(key, bundle: LocalizationResources.bundle, comment: "")
}

/// Native SwiftPM's generated `Bundle.module` for an executable target only
/// searches beside the `.app` and in the build tree, then traps. The packaged
/// app ships the bundle in Contents/Resources, so look there first (same
/// pattern as CoreKit's `SymairaThemeResources`).
enum LocalizationResources {
    static let bundleName = "SymairaEraseMe_SymairaEraseMe.bundle"
    static let bundle = packagedBundle(in: Bundle.main.resourceURL) ?? Bundle.module

    static func packagedBundle(in directory: URL?) -> Bundle? {
        directory.flatMap { Bundle(url: $0.appendingPathComponent(bundleName)) }
    }
}
