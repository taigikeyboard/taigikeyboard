#!/usr/bin/env bash
# Build `RustTaigi.xcframework` and copy it (plus the swift-bridge generated
# `RustTaigi.swift`) to the committed stable path `ios/RustEngine/`.
#
# Usage:
#   build-xcframework.sh           # release (no panic-injector)
#   build-xcframework.sh --dev     # dev (with --features panic-injector for T1)
#
# TAIGI_IOS_TARGETS (space-separated triples) narrows the set for a test-only
# build: .github/workflows/ios.yml sets it to aarch64-apple-ios-sim, since the
# hosted simulator runner only links the arm64 simulator slice. Never set it for
# a release or TestFlight build — those need all three default triples.
#
# Run the release variant before any TestFlight build; run the dev variant
# before `make ios-test` so RustEngineBridgeTests.test_T1_* can drive the
# Rust catch_unwind boundary.

set -euo pipefail

DEV=0
case "${1:-}" in
    "") ;;
    --dev) DEV=1 ;;
    *)
        echo "usage: $0 [--dev]" >&2
        exit 2
        ;;
esac
if [[ $# -gt 1 ]]; then
    echo "usage: $0 [--dev]" >&2
    exit 2
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
ENGINE_DIR="$REPO_ROOT/engine"

# Header/modulemap layout + Swift wrapper patching are shared with the macOS
# build; both platforms link the same swift-ffi crate.
source "$SCRIPT_DIR/lib/swift-bridge-artifacts.sh"
source "$SCRIPT_DIR/lib/e2e-trace-guard.sh"
OUT_DIR="$ENGINE_DIR/target/d9.2-out"
FRAMEWORK_NAME="RustTaigi"
LIB_NAME="librust_taigi.a"
DEST_DIR="$REPO_ROOT/ios/RustEngine"
# Matches the app + keyboard-extension IPHONEOS_DEPLOYMENT_TARGET in
# ios/TaigiKeyboard.xcodeproj. Set explicitly because `cc` (bundled sqlite3 via
# rusqlite) otherwise targets the SDK version, so the linker warns the archive
# was built for a newer iOS than the app supports.
export IPHONEOS_DEPLOYMENT_TARGET=17.0

cd "$ENGINE_DIR"

# Deterministic clean per plan v3 H3 — replaces freshness checks with one
# full rebuild per invocation (xcframework build is < 60s on M-series).
rm -rf "$OUT_DIR"
mkdir -p "$OUT_DIR"

CARGO_FLAGS=(build --release -p swift-ffi)
if [[ $DEV -eq 1 ]]; then
    CARGO_FLAGS+=(--features panic-injector)
fi

if [[ -z "${TAIGI_IOS_TARGETS+x}" ]]; then
    raw_targets="aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios"
else
    raw_targets="$(printf '%s' "$TAIGI_IOS_TARGETS" | tr '\r\n\t' '   ')"
fi
TARGET_TRIPLES=()
read -r -a TARGET_TRIPLES <<< "$raw_targets" || true
if [[ ${#TARGET_TRIPLES[@]} -eq 0 ]]; then
    echo "error: TAIGI_IOS_TARGETS is empty" >&2
    exit 1
fi

has_device=0
seen_sim_arm64=0
seen_sim_x86_64=0
SIM_TRIPLES=()
for triple in "${TARGET_TRIPLES[@]}"; do
    case "$triple" in
        aarch64-apple-ios)
            if [[ $has_device -eq 1 ]]; then
                echo "error: duplicate target '$triple' in TAIGI_IOS_TARGETS" >&2
                exit 1
            fi
            has_device=1
            ;;
        aarch64-apple-ios-sim)
            if [[ $seen_sim_arm64 -eq 1 ]]; then
                echo "error: duplicate target '$triple' in TAIGI_IOS_TARGETS" >&2
                exit 1
            fi
            seen_sim_arm64=1
            SIM_TRIPLES+=("$triple")
            ;;
        x86_64-apple-ios)
            if [[ $seen_sim_x86_64 -eq 1 ]]; then
                echo "error: duplicate target '$triple' in TAIGI_IOS_TARGETS" >&2
                exit 1
            fi
            seen_sim_x86_64=1
            SIM_TRIPLES+=("$triple")
            ;;
        *)
            echo "error: unsupported iOS target '$triple' (expected aarch64-apple-ios, aarch64-apple-ios-sim, or x86_64-apple-ios)" >&2
            exit 1
            ;;
    esac
done
BRIDGE_TRIPLE="${TARGET_TRIPLES[0]}"
TARGET_LIST="${TARGET_TRIPLES[*]}"

for triple in "${TARGET_TRIPLES[@]}"; do
    cargo "${CARGO_FLAGS[@]}" --target "$triple"
done

# Same argv as the build above, so cargo resolves the OUT_DIR of the exact
# fingerprint that produced the archive for $BRIDGE_TRIPLE (release vs panic-injector).
BRIDGE_OUT_DIR="$(swift_bridge_find_out_dir "$ENGINE_DIR" swift-ffi "${CARGO_FLAGS[@]}" --target "$BRIDGE_TRIPLE")"

HEADERS_DIR="$OUT_DIR/Headers"
swift_bridge_stage_headers "$BRIDGE_OUT_DIR" "$HEADERS_DIR" "$FRAMEWORK_NAME"

BUILT_LIBS=()
XCFRAMEWORK_ARGS=()
if [[ $has_device -eq 1 ]]; then
    DEVICE_LIB="$ENGINE_DIR/target/aarch64-apple-ios/release/$LIB_NAME"
    BUILT_LIBS+=("$DEVICE_LIB")
    XCFRAMEWORK_ARGS+=(-library "$DEVICE_LIB" -headers "$HEADERS_DIR")
fi

if [[ ${#SIM_TRIPLES[@]} -gt 0 ]]; then
    SIM_THIN_LIBS=()
    for triple in "${SIM_TRIPLES[@]}"; do
        SIM_THIN_LIBS+=("$ENGINE_DIR/target/$triple/release/$LIB_NAME")
    done
    # lipo works for both a single simulator slice and a fat arm64+x86_64 archive.
    SIM_LIB="$OUT_DIR/librust_taigi-sim.a"
    lipo -create "${SIM_THIN_LIBS[@]}" -output "$SIM_LIB"
    BUILT_LIBS+=("$SIM_LIB")
    XCFRAMEWORK_ARGS+=(-library "$SIM_LIB" -headers "$HEADERS_DIR")
fi

e2e_trace_assert_absent "${BUILT_LIBS[@]}"

xcodebuild -create-xcframework \
    "${XCFRAMEWORK_ARGS[@]}" \
    -output "$OUT_DIR/$FRAMEWORK_NAME.xcframework"

swift_bridge_stage_wrappers "$BRIDGE_OUT_DIR" "$OUT_DIR" "$FRAMEWORK_NAME"

# Idempotent copy to the committed stable path.
mkdir -p "$DEST_DIR"
rm -rf "$DEST_DIR/$FRAMEWORK_NAME.xcframework"
cp -R "$OUT_DIR/$FRAMEWORK_NAME.xcframework" "$DEST_DIR/$FRAMEWORK_NAME.xcframework"
cp "$OUT_DIR/$FRAMEWORK_NAME.swift" "$DEST_DIR/$FRAMEWORK_NAME.swift"
cp "$OUT_DIR/SwiftBridgeCore.swift" "$DEST_DIR/SwiftBridgeCore.swift" 2>/dev/null || true

# `panic_for_test` symbol is always present in the swift-bridge surface
# because the macro does not allow `#[cfg]` on bridge items. The function
# body is `#[cfg]`-gated: in release it returns FAIL_INVARIANT instead of
# panicking. Production app code never references the symbol; the test
# target does. The Android side enforces strict symbol absence in release.
echo "release/dev symbol surface (informational):"
nm "${BUILT_LIBS[0]}" 2>/dev/null | grep -E '(process_request_bytes|install_logger_sink|set_log_level|panic_for_test)' || true

if [[ $DEV -eq 1 ]]; then
    echo "ok — DEV RustTaigi.xcframework (panic-injector ON; targets: $TARGET_LIST) staged at $DEST_DIR"
else
    echo "ok — RELEASE RustTaigi.xcframework (targets: $TARGET_LIST) staged at $DEST_DIR"
fi
