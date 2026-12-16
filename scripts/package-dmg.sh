#!/bin/bash
set -euo pipefail

# Make sure we are at the repository root
cd "$(dirname "$0")/.."
REPO_ROOT="$(pwd)"
ICON_SOURCE="$REPO_ROOT/assets/branding/AppIcon.icon"
ICNS_SOURCE="$REPO_ROOT/assets/branding/AppIcon.icns"

# Product name with a space (display convention); technical SPM package and
# target names stay unchanged.
APP_NAME="Symaira EraseMe"

# Parse CLI arguments
APP_ONLY="${APP_ONLY:-false}"
DMG_ONLY="${DMG_ONLY:-false}"
REQUIRE_SIGNING="${REQUIRE_SIGNING:-false}"
REQUIRE_COMPILED_ICON="${REQUIRE_COMPILED_ICON:-false}"

while [ "$#" -gt 0 ]; do
    case "$1" in
        --app-only)
            APP_ONLY="true"
            shift
            ;;
        --dmg-only)
            DMG_ONLY="true"
            shift
            ;;
        --require-signing)
            REQUIRE_SIGNING="true"
            shift
            ;;
        --non-release-test)
            REQUIRE_SIGNING="false"
            shift
            ;;
        *)
            echo "Unknown argument: $1" >&2
            echo "Usage: $0 [--app-only | --dmg-only] [--require-signing] [--non-release-test]" >&2
            exit 2
            ;;
    esac
done

if [ "$APP_ONLY" = "true" ] && [ "$DMG_ONLY" = "true" ]; then
    echo "Error: cannot specify both --app-only and --dmg-only." >&2
    exit 2
fi

# Version for Info.plist and the DMG filename. Release workflows pass VERSION
# explicitly; local tagged builds use the exact Git tag.
VERSION="${VERSION:-}"
if [ -z "$VERSION" ]; then
    TAG="$(git describe --exact-match --tags 2>/dev/null || true)"
    case "$TAG" in
        v*) VERSION="${TAG#v}" ;;
    esac
fi
if [ -z "$VERSION" ]; then
    echo "Error: set VERSION or run from an exact release tag." >&2
    exit 1
fi

# Detect Xcode or Xcode-beta for SwiftUI macro support
if [ -z "${DEVELOPER_DIR:-}" ]; then
    if [ -d "/Applications/Xcode.app/Contents/Developer" ]; then
        export DEVELOPER_DIR="/Applications/Xcode.app/Contents/Developer"
    elif [ -d "/Applications/Xcode-beta.app/Contents/Developer" ]; then
        export DEVELOPER_DIR="/Applications/Xcode-beta.app/Contents/Developer"
    else
        echo "Warning: No Xcode found. SwiftUI macros may not resolve."
    fi
fi

# Overridable so concurrent test processes do not share one staging directory
# and race each other in asset-catalog/ICNS generation (#873).
STAGE_DIR="${STAGE_DIR:-$REPO_ROOT/app/SymairaEraseMe/.build/dmg-stage}"
APP_BUNDLE="$STAGE_DIR/$APP_NAME.app"
DIST_DIR="${DIST_DIR:-$REPO_ROOT/dist}"
DMG_PATH="$DIST_DIR/Symaira-EraseMe-${VERSION}-macos.dmg"

CODESIGN_KEYCHAIN_ARGS=()
if [ -n "${KEYCHAIN_PATH:-}" ] && [ -f "$KEYCHAIN_PATH" ]; then
    CODESIGN_KEYCHAIN_ARGS=(--keychain "$KEYCHAIN_PATH")
fi

if [ "$DMG_ONLY" != "true" ]; then
    echo "Building SymairaEraseMe in Release mode..."
    cd app/SymairaEraseMe
    # ponytail: Swift Build currently stamps the deployment target as the SDK
    # (14.0), disabling native Liquid Glass. Native SwiftPM records the real SDK.
    # Remove this workaround once Swift Build preserves LC_BUILD_VERSION.sdk.
    SWIFT_BUILD_ARGS=(--build-system native -c release --jobs "${SWIFT_BUILD_JOBS:-2}")
    if [ -n "${SWIFT_SCRATCH_PATH:-}" ]; then
        SWIFT_BUILD_ARGS+=(--scratch-path "$SWIFT_SCRATCH_PATH")
    fi
    swift build "${SWIFT_BUILD_ARGS[@]}"
    SWIFT_BIN_PATH="$(swift build "${SWIFT_BUILD_ARGS[@]}" --show-bin-path)"
    cd ../..

    BUILD_DIR="$SWIFT_BIN_PATH"

    echo "Building the self-contained Rust MCP server..."
    "$REPO_ROOT/scripts/build-app-backends.sh" "$BUILD_DIR" release

    echo "Creating App Bundle structure..."
    rm -rf "$STAGE_DIR"
    mkdir -p "$APP_BUNDLE/Contents/MacOS"
    mkdir -p "$APP_BUNDLE/Contents/Resources"
    cp -R "$ICON_SOURCE" "$APP_BUNDLE/Contents/Resources/AppIcon.icon"
    cp "$ICNS_SOURCE" "$APP_BUNDLE/Contents/Resources/AppIcon.icns"
    if ACTOOL="$(xcrun --find actool 2>/dev/null || true)" && [ -n "$ACTOOL" ]; then
        ICON_BUILD_DIR="$APP_BUNDLE/Contents/Resources/.AppIcon-compiled"
        mkdir -p "$ICON_BUILD_DIR"
        "$ACTOOL" \
            --compile "$ICON_BUILD_DIR" \
            --platform macosx \
            --target-device mac \
            --minimum-deployment-target 26.0 \
            --app-icon AppIcon \
            --include-all-app-icons \
            --enable-on-demand-resources NO \
            --development-region en \
            --output-partial-info-plist "$ICON_BUILD_DIR/partial.plist" \
            "$ICON_SOURCE" < /dev/null
        if [ -f "$ICON_BUILD_DIR/Assets.car" ]; then
            cp "$ICON_BUILD_DIR/Assets.car" "$APP_BUNDLE/Contents/Resources/Assets.car"
        elif [ "$REQUIRE_COMPILED_ICON" = "true" ]; then
            echo "Release requires a compiled Assets.car; actool produced none." >&2
            exit 1
        else
            echo "Warning: actool produced no Assets.car; keeping the approved ICNS fallback only." >&2
        fi
        rm -rf "$ICON_BUILD_DIR"
    elif [ "$REQUIRE_COMPILED_ICON" = "true" ]; then
        echo "Release requires an Xcode 26+ actool that supports .icon; actool is unavailable." >&2
        exit 1
    else
        echo "Warning: actool unavailable; keeping the approved ICNS fallback only." >&2
    fi

    echo "Copying Swift and Rust binaries..."
    cp "$BUILD_DIR/SymairaEraseMe" "$APP_BUNDLE/Contents/MacOS/$APP_NAME"
    cp "$BUILD_DIR/symeraseme" "$APP_BUNDLE/Contents/MacOS/symeraseme"
    chmod 0755 "$APP_BUNDLE/Contents/MacOS/$APP_NAME" "$APP_BUNDLE/Contents/MacOS/symeraseme"
    test -x "$APP_BUNDLE/Contents/MacOS/symeraseme"

    # Bundle.module resolves from the app resources. Keep the shared
    # font/license and shader resources with the distributable, not in a cache.
    for resource_bundle in "$BUILD_DIR"/*.bundle; do
        [ -d "$resource_bundle" ] || continue
        cp -R "$resource_bundle" "$APP_BUNDLE/Contents/Resources/"
    done
    # Native SwiftPM copies String Catalogs verbatim; Foundation only reads
    # compiled .lproj tables at runtime (#1443). Compile them in place.
    while IFS= read -r -d '' catalog; do
        xcrun xcstringstool compile "$catalog" --output-directory "$(dirname "$catalog")"
        rm "$catalog"
    done < <(find "$APP_BUNDLE/Contents/Resources" -name '*.xcstrings' -print0)
    APP_STRINGS="$APP_BUNDLE/Contents/Resources/SymairaEraseMe_SymairaEraseMe.bundle"
    if [ -d "$APP_STRINGS/Contents/Resources" ]; then
        APP_STRINGS="$APP_STRINGS/Contents/Resources"
    fi
    test -s "$APP_STRINGS/de.lproj/Localizable.strings"
    THEME_RESOURCES="$APP_BUNDLE/Contents/Resources/symaira-corekit_SymairaTheme.bundle"
    if [ -d "$THEME_RESOURCES/Contents/Resources" ]; then
        THEME_RESOURCES="$THEME_RESOURCES/Contents/Resources"
    fi
    test -s "$THEME_RESOURCES/GoogleSansFlex.ttf"
    test -s "$THEME_RESOURCES/GoogleSansFlex-OFL.txt"
    # Xcode's SwiftPM backend compiles Metal. Native SwiftPM copies its source;
    # compile that source only when no library was produced by the build.
    if [ ! -s "$THEME_RESOURCES/default.metallib" ]; then
        test -s "$THEME_RESOURCES/SymairaTopo.metal"
        xcrun -sdk macosx metal -target air64-apple-macos14.0 \
            -c "$THEME_RESOURCES/SymairaTopo.metal" -o "$BUILD_DIR/SymairaTopo.air"
        xcrun -sdk macosx metallib "$BUILD_DIR/SymairaTopo.air" \
            -o "$THEME_RESOURCES/default.metallib"
    fi
    test -s "$THEME_RESOURCES/default.metallib"

    echo "Writing Info.plist..."
    cat <<EOF > "$APP_BUNDLE/Contents/Info.plist"
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key>
    <string>$APP_NAME</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon.icns</string>
    <key>CFBundleIconName</key>
    <string>AppIcon</string>
    <key>CFBundleIdentifier</key>
    <string>com.symaira.eraseme</string>
    <key>CFBundleDisplayName</key>
    <string>Symaira EraseMe</string>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleLocalizations</key>
    <array>
        <string>en</string>
        <string>de</string>
    </array>
    <key>CFBundleName</key>
    <string>Symaira EraseMe</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>$VERSION</string>
    <key>CFBundleVersion</key>
    <string>1</string>
    <key>LSMinimumSystemVersion</key>
    <string>14.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
EOF

    # The approved icon is copied and guarded before signing; do not silently
    # fall back to a stale legacy asset.
    "$REPO_ROOT/scripts/verify-app-icon.sh" "$APP_BUNDLE"

    # --- Code Signing ---
    # Sign nested binary with hardened runtime, then sign app bundle with hardened runtime.
    if [ -n "${CODESIGN_IDENTITY:-}" ]; then
        echo "Signing app bundle with identity: $CODESIGN_IDENTITY"
        # Sign the Rust backend before signing the containing app.
        for backend in symeraseme; do
            codesign --remove-signature "$APP_BUNDLE/Contents/MacOS/$backend" || true
            codesign --force --timestamp --options runtime \
                ${CODESIGN_KEYCHAIN_ARGS[@]+"${CODESIGN_KEYCHAIN_ARGS[@]}"} \
                -s "$CODESIGN_IDENTITY" \
                "$APP_BUNDLE/Contents/MacOS/$backend"
            codesign --verify --strict --verbose=2 "$APP_BUNDLE/Contents/MacOS/$backend"
            codesign -dvvv "$APP_BUNDLE/Contents/MacOS/$backend" 2>&1
        done
        codesign --deep --force --timestamp --options runtime \
            ${CODESIGN_KEYCHAIN_ARGS[@]+"${CODESIGN_KEYCHAIN_ARGS[@]}"} \
            -s "$CODESIGN_IDENTITY" \
            "$APP_BUNDLE"
        codesign --verify --deep --strict --verbose=2 "$APP_BUNDLE"
        echo "Verifying signature..."
        codesign -dvvv "$APP_BUNDLE" 2>&1 | head -5
    elif [ "$REQUIRE_SIGNING" = "true" ]; then
        echo "Error: CODESIGN_IDENTITY is required when signing is required." >&2
        exit 1
    else
        echo "CODESIGN_IDENTITY not set. Skipping code signing (non-release test mode only)."
    fi

    if [ "$APP_ONLY" = "true" ]; then
        echo "App bundle staged successfully: $APP_BUNDLE"
        exit 0
    fi
fi

if [ ! -d "$APP_BUNDLE" ]; then
    echo "Error: staged app bundle not found at $APP_BUNDLE" >&2
    exit 1
fi

scripts/verify-app-icon.sh "$APP_BUNDLE"

echo "Creating DMG..."
mkdir -p "$DIST_DIR"
rm -f "$DIST_DIR/SymairaEraseMe.dmg"   # legacy unversioned name from older releases
rm -f "$DMG_PATH"
scripts/create-symaira-dmg.sh \
    "$APP_BUNDLE" \
    "$DMG_PATH" \
    "Symaira EraseMe"

test -f "$DMG_PATH"

if [ -n "${CODESIGN_IDENTITY:-}" ]; then
    echo "Signing DMG container with Developer ID: $CODESIGN_IDENTITY"
    codesign --force --sign "$CODESIGN_IDENTITY" --timestamp \
        ${CODESIGN_KEYCHAIN_ARGS[@]+"${CODESIGN_KEYCHAIN_ARGS[@]}"} \
        "$DMG_PATH"
    echo "Verifying DMG signature..."
    codesign --verify --strict --verbose=2 "$DMG_PATH"
elif [ "$REQUIRE_SIGNING" = "true" ]; then
    echo "Error: CODESIGN_IDENTITY is required for DMG signing." >&2
    exit 1
else
    echo "CODESIGN_IDENTITY not set. Skipping DMG signing (non-release test mode only)."
fi

echo "DMG successfully created: $DMG_PATH"
