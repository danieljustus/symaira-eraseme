#!/bin/bash
# tests/test_release_dmg.sh
# Direct mock tests for scripts/package-dmg.sh modes, signing gates, and fail-closed behaviors.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TEST_DIR="$(mktemp -d)"
MOCK_BIN="$TEST_DIR/mock_bin"
MOCK_LOG="$TEST_DIR/invocations.log"

# Everything this script writes stays inside TEST_DIR, so concurrent
# `go test ./...` processes cannot share `.build/dmg-stage` or `dist/` and race
# each other in asset-catalog/ICNS generation (#873). package-dmg.sh takes both
# paths from the environment.
export STAGE_DIR="$TEST_DIR/dmg-stage"
export DIST_DIR="$TEST_DIR/dist"
mkdir -p "$STAGE_DIR" "$DIST_DIR"

cleanup() {
    rm -rf "$TEST_DIR"
}
trap cleanup EXIT

mkdir -p "$MOCK_BIN"

# --- Setup Mock Executables for package-dmg.sh ---

# mock swift
cat <<'MOCK' > "$MOCK_BIN/swift"
#!/bin/bash
echo "swift $*" >> "$MOCK_LOG"

SWIFT_BIN="$TEST_DIR/mock_swift_bin"
mkdir -p "$SWIFT_BIN"
touch "$SWIFT_BIN/SymairaEraseMe"
chmod +x "$SWIFT_BIN/SymairaEraseMe"
RESOURCE_DIR="$SWIFT_BIN/symaira-corekit_SymairaTheme.bundle/Contents/Resources"
mkdir -p "$RESOURCE_DIR"
for resource in GoogleSansFlex.ttf GoogleSansFlex-OFL.txt default.metallib; do
    printf 'packaging fixture: %s\n' "$resource" > "$RESOURCE_DIR/$resource"
done
# Native SwiftPM ships the String Catalog verbatim (#1443).
mkdir -p "$SWIFT_BIN/SymairaEraseMe_SymairaEraseMe.bundle"
cp "$REPO_ROOT/app/SymairaEraseMe/Sources/SymairaEraseMe/Resources/Localizable.xcstrings" \
    "$SWIFT_BIN/SymairaEraseMe_SymairaEraseMe.bundle/"

case "$*" in
    *--show-bin-path*)
        echo "$SWIFT_BIN"
        exit 0
        ;;
    *)
        exit 0
        ;;
esac
MOCK

# mock cargo: report the actual output path using Cargo's JSON build protocol.
cat <<'MOCK' > "$MOCK_BIN/cargo"
#!/bin/bash
echo "cargo $*" >> "$MOCK_LOG"
RUST_BIN="$TEST_DIR/mock_rust_bin/symeraseme-rust"
mkdir -p "$(dirname "$RUST_BIN")"
printf '#!/bin/sh\nprintf "symeraseme version 0.13.0\\n"\n' > "$RUST_BIN"
chmod +x "$RUST_BIN"
python3 -c 'import json,sys; print(json.dumps({"reason":"compiler-artifact","target":{"name":"symeraseme-rust"},"executable":sys.argv[1]}))' "$RUST_BIN"
MOCK

# mock go
cat <<'MOCK' > "$MOCK_BIN/go"
#!/bin/bash
echo "go $*" >> "$MOCK_LOG"

OUT=""
while [ "$#" -gt 0 ]; do
    if [ "$1" = "-o" ]; then
        OUT="$2"
        shift 2
    else
        shift
    fi
done

if [ -n "$OUT" ]; then
    mkdir -p "$(dirname "$OUT")"
    touch "$OUT"
    chmod +x "$OUT"
fi
exit 0
MOCK

# mock codesign
cat <<'MOCK' > "$MOCK_BIN/codesign"
#!/bin/bash
echo "codesign $*" >> "$MOCK_LOG"

case "${1:-}" in
    --remove-signature)
        exit 0
        ;;
    -dvvv)
        echo "Executable=$2"
        echo "Identifier=com.symaira.eraseme"
        echo "CodeDirectory flags=0x10000(runtime)"
        echo "Authority=Developer ID Application: Symaira Inc (TEST1234)"
        exit 0
        ;;
    --verify)
        exit 0
        ;;
    *)
        exit 0
        ;;
esac
MOCK

# mock hdiutil
cat <<'MOCK' > "$MOCK_BIN/hdiutil"
#!/bin/bash
echo "hdiutil $*" >> "$MOCK_LOG"

case "${1:-}" in
    create)
        DMG="${@: -1}"
        mkdir -p "$(dirname "$DMG")"
        echo "mock-dmg-content" > "$DMG"
        exit 0
        ;;
    attach)
        printf '/dev/disk99\tGUID_partition_scheme\t\n/dev/disk99s1\tApple_HFS\t/Volumes/mock_volume\n'
        exit 0
        ;;
    detach)
        exit 0
        ;;
    convert)
        OUT=""
        while [ "$#" -gt 0 ]; do
            if [ "$1" = "-o" ]; then
                OUT="$2"
                shift 2
            else
                shift
            fi
        done
        if [ -n "$OUT" ]; then
            mkdir -p "$(dirname "$OUT")"
            echo "mock-udzo-dmg-content" > "$OUT"
        fi
        exit 0
        ;;
    *)
        exit 0
        ;;
esac
MOCK

# mock osascript
cat <<'MOCK' > "$MOCK_BIN/osascript"
#!/bin/bash
echo "osascript $*" >> "$MOCK_LOG"
exit 0
MOCK

chmod +x "$MOCK_BIN"/*
export PATH="$MOCK_BIN:$PATH"
export MOCK_LOG
export TEST_DIR
export REPO_ROOT

# --- Test 1: package-dmg.sh without credentials (local non-release test mode) ---
test_local_test_mode_without_credentials() {
    echo "--- Running Test: local packaging test mode without credentials ---"
    rm -f "$MOCK_LOG"
    rm -f "$DIST_DIR"/Symaira-EraseMe-*-macos.dmg

    local OUT
    if OUT="$(VERSION="0.13.0" "$REPO_ROOT/scripts/package-dmg.sh" 2>&1)"; then
        :
    else
        local EXIT_CODE=$?
        printf '%s\n' "$OUT" >&2
        echo "FAIL: local packaging exited with status $EXIT_CODE" >&2
        return "$EXIT_CODE"
    fi
    echo "$OUT" | grep -q "CODESIGN_IDENTITY not set. Skipping code signing (non-release test mode only)."
    echo "$OUT" | grep -q "DMG successfully created"
    test -f "$DIST_DIR/Symaira-EraseMe-0.13.0-macos.dmg"
    echo "PASS: local packaging test mode succeeded without credentials"
}

# --- Test 2: package-dmg.sh with REQUIRE_SIGNING fails closed without credentials ---
test_require_signing_fails_closed() {
    echo "--- Running Test: package-dmg.sh fails closed with REQUIRE_SIGNING=true ---"
    rm -f "$MOCK_LOG"
    local EXIT_CODE=0
    VERSION="0.13.0" REQUIRE_SIGNING=true "$REPO_ROOT/scripts/package-dmg.sh" >/dev/null 2>&1 || EXIT_CODE=$?
    if [ "$EXIT_CODE" -eq 0 ]; then
        echo "FAIL: package-dmg.sh should fail closed when REQUIRE_SIGNING=true and CODESIGN_IDENTITY is absent" >&2
        exit 1
    fi
    echo "PASS: package-dmg.sh fails closed when credentials are absent"
}

# --- Test 3: package-dmg.sh --app-only and --dmg-only modes ---
test_package_dmg_modes() {
    echo "--- Running Test: package-dmg.sh --app-only and --dmg-only flags ---"
    rm -f "$MOCK_LOG"
    rm -f "$DIST_DIR"/Symaira-EraseMe-*-macos.dmg

    # 1. Test --app-only with signing identity
    CODESIGN_IDENTITY="Developer ID Application: Symaira Inc (TEST1234)" \
    VERSION="0.13.0" \
    "$REPO_ROOT/scripts/package-dmg.sh" --app-only

    local APP_BUNDLE="$STAGE_DIR/Symaira EraseMe.app"
    for resource in GoogleSansFlex.ttf GoogleSansFlex-OFL.txt default.metallib; do
        cmp "$TEST_DIR/mock_swift_bin/symaira-corekit_SymairaTheme.bundle/Contents/Resources/$resource" \
            "$APP_BUNDLE/Contents/Resources/symaira-corekit_SymairaTheme.bundle/Contents/Resources/$resource"
    done
    local APP_STRINGS="$APP_BUNDLE/Contents/Resources/SymairaEraseMe_SymairaEraseMe.bundle"
    test ! -e "$APP_STRINGS/Localizable.xcstrings"
    plutil -p "$APP_STRINGS/de.lproj/Localizable.strings" | grep -q '"New Campaign" => "Neue Kampagne"'
    test -d "$APP_BUNDLE/Contents/Resources/AppIcon.icon"
    test -f "$APP_BUNDLE/Contents/Resources/AppIcon.icns"
    "$REPO_ROOT/scripts/verify-app-icon.sh" "$APP_BUNDLE"
    python3 -c 'import plistlib,sys; p=plistlib.load(open(sys.argv[1],"rb")); assert p.get("CFBundleIconName")=="AppIcon"; assert p.get("CFBundleIconFile")=="AppIcon.icns"' "$APP_BUNDLE/Contents/Info.plist"
    test ! -f "$DIST_DIR/Symaira-EraseMe-0.13.0-macos.dmg"

    # Only the Rust backend is bundled; no Go compiler is needed.
    test -x "$APP_BUNDLE/Contents/MacOS/symeraseme"
    test ! -e "$APP_BUNDLE/Contents/MacOS/symeraseme-go"
    cmp "$TEST_DIR/mock_rust_bin/symeraseme-rust" "$APP_BUNDLE/Contents/MacOS/symeraseme"
    grep -q 'cargo build --locked -p symeraseme-cli --bin symeraseme-rust --release' "$MOCK_LOG"
    if grep -q '^go ' "$MOCK_LOG"; then
        echo "FAIL: Rust-only app packaging invoked Go" >&2
        return 1
    fi
    # Verify the Rust backend is signed before the outer app bundle.
    python3 - "$MOCK_LOG" "$APP_BUNDLE" <<'PYCODE'
import pathlib, sys
lines = pathlib.Path(sys.argv[1]).read_text().splitlines()
app = sys.argv[2]
outer = next(i for i, line in enumerate(lines) if line.startswith('codesign --deep --force') and line.endswith(app))
for name in ('symeraseme',):
    nested = next(i for i, line in enumerate(lines) if line.startswith('codesign --force') and line.endswith(app + '/Contents/MacOS/' + name))
    assert nested < outer
PYCODE
    grep -q "codesign.*symeraseme" "$MOCK_LOG"
    grep -q "codesign.*Symaira EraseMe.app" "$MOCK_LOG"

    # 2. Test --dmg-only with signing identity
    CODESIGN_IDENTITY="Developer ID Application: Symaira Inc (TEST1234)" \
    VERSION="0.13.0" \
    "$REPO_ROOT/scripts/package-dmg.sh" --dmg-only

    test -f "$DIST_DIR/Symaira-EraseMe-0.13.0-macos.dmg"
    grep -q "codesign.*Symaira-EraseMe-0.13.0-macos.dmg" "$MOCK_LOG"

    # Development and packaged apps must use the same SDK-preserving backend.
    SYMERASEME_RUST_TEST_BINARY="$TEST_DIR/mock_rust_bin/symeraseme-rust" \
        "$REPO_ROOT/app/SymairaEraseMe/build.sh" --configuration release
    python3 - "$MOCK_LOG" <<'PYCODE'
import pathlib, sys
builds = [line for line in pathlib.Path(sys.argv[1]).read_text().splitlines()
          if line.startswith('swift build ')]
assert len(builds) == 4, builds
assert all('--build-system native' in line for line in builds), builds
PYCODE

    echo "PASS: package-dmg.sh --app-only and --dmg-only succeeded"
}

test_local_test_mode_without_credentials
test_require_signing_fails_closed
test_package_dmg_modes

echo "=== All package-dmg.sh mock tests passed! ==="
