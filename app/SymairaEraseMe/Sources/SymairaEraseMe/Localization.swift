import Foundation

/// Product-owned lookup (COPY-1). The English source text is the key; the
/// compiled `Localizable.xcstrings` in `Bundle.module` supplies the German
/// translation for the system language.
///
/// Always pass literal English text, never an interpolated value: format
/// arguments belong in the key (`"Page %d of %d"`), so the catalog can match
/// the same sentence in both languages.
func L(_ key: String) -> String {
    NSLocalizedString(key, bundle: .module, comment: "")
}
