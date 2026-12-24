#!/usr/bin/env bash
# The Android APK a mobile GitHub release carries, signed with the project's own
# key — not Google Play's, which Google holds and which signs only what Play
# serves. Setup and key custody: docs/architecture/manual-release-notes.md
# § One-time: the APK signing key.
#
# Usage: android-apk.sh certificate        print the key's certificate SHA-256
#        android-apk.sh check              prove a build could be signed now
#        android-apk.sh build <version>    build, sign and verify; the last line
#                                          on stdout is the APK's path, and its
#                                          .sha256 is beside it
#
# `build` packages the jniLibs in the tree: run `make build` first
# (release-mobile.sh does).
#
# Environment:
#   TAIGI_APK_KEYSTORE            keystore path (default below)
#   TAIGI_APK_KEYSTORE_PASSWORD   asked for on the terminal when unset

set -euo pipefail

fail() {
    echo "error: $*" >&2
    exit 1
}

REPOSITORY_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
ANDROID_DIR="$REPOSITORY_DIR/android"
KEYSTORE="${TAIGI_APK_KEYSTORE:-$HOME/.taigikeyboard/android-release.p12}"
KEY_ALIAS=taigikeyboard
# Every APK must carry this certificate: Android refuses an update signed by
# another key, so one release signed wrongly strands everyone who installed it.
CERTIFICATE_FILE="$ANDROID_DIR/release-certificate.sha256"
SETUP="docs/architecture/manual-release-notes.md § One-time: the APK signing key"

# Out of the environment at once: Gradle's daemon keeps the one it starts with.
password="${TAIGI_APK_KEYSTORE_PASSWORD:-}"
unset TAIGI_APK_KEYSTORE_PASSWORD

require_password() {
    [[ -f "$KEYSTORE" ]] || fail "no keystore at $KEYSTORE — see $SETUP"
    [[ -z "$password" ]] || return 0
    read -rsp "Password for $KEYSTORE: " password < /dev/tty
    echo >&2
}

key_certificate() {
    local digest
    # keytool prints its errors on stdout, so a failed run still has a digest.
    digest="$(PASSWORD="$password" keytool -exportcert -keystore "$KEYSTORE" -alias "$KEY_ALIAS" \
        -storepass:env PASSWORD | shasum -a 256 | cut -d' ' -f1)" ||
        fail "cannot read '$KEY_ALIAS' from $KEYSTORE (wrong password?)"
    echo "$digest"
}

find_build_tools() {
    # The rule engine/scripts/build-android-libs.sh finds the NDK by.
    local sdk="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
    [[ -d "$sdk/build-tools" ]] || fail "no Android SDK build-tools: set ANDROID_HOME"
    BUILD_TOOLS="$(printf '%s\n' "$sdk"/build-tools/* | sort -V | tail -1)"
    [[ -x "$BUILD_TOOLS/apksigner" && -x "$BUILD_TOOLS/zipalign" ]] ||
        fail "no apksigner / zipalign in $BUILD_TOOLS"
}

check() {
    local actual
    find_build_tools
    [[ -f "$CERTIFICATE_FILE" ]] || fail "missing $CERTIFICATE_FILE — see $SETUP"
    CERTIFICATE="$(< "$CERTIFICATE_FILE")"
    [[ "$CERTIFICATE" =~ ^[0-9a-f]{64}$ ]] || fail "$CERTIFICATE_FILE is not one SHA-256"
    require_password
    actual="$(key_certificate)"
    [[ "$actual" == "$CERTIFICATE" ]] ||
        fail "$KEYSTORE holds certificate $actual, not the released one ($CERTIFICATE)"
}

build() {
    local version="$1" metadata unsigned output_dir apk signers
    check
    "$ANDROID_DIR/gradlew" -p "$ANDROID_DIR" :app:assembleRelease --console=plain >&2

    metadata="$ANDROID_DIR/app/build/outputs/apk/release/output-metadata.json"
    unsigned="$(python3 -c '
import json, sys
(apk,) = json.load(open(sys.argv[1], encoding="utf-8"))["elements"]
if apk["versionName"] != sys.argv[2]:
    sys.exit("error: Gradle built %s, not %s" % (apk["versionName"], sys.argv[2]))
print(apk["outputFile"])' "$metadata" "$version")"

    # Under build/, so git ignores it and it outlives a failed publish.
    output_dir="$ANDROID_DIR/app/build/github-release"
    apk="$output_dir/TaigiKeyboard-$version.apk"
    rm -rf "$output_dir"
    mkdir -p "$output_dir"
    PASSWORD="$password" "$BUILD_TOOLS/apksigner" sign --ks "$KEYSTORE" --ks-key-alias "$KEY_ALIAS" \
        --ks-pass env:PASSWORD --v4-signing-enabled false \
        --out "$apk" "$(dirname "$metadata")/$unsigned" >&2

    # 16 KB pages, as engine/scripts/build-android-libs.sh checks for the .so.
    "$BUILD_TOOLS/zipalign" -c -P 16 4 "$apk" >&2 || fail "$apk is not aligned"
    signers="$("$BUILD_TOOLS/apksigner" verify --print-certs "$apk" |
        sed -n 's/.*certificate SHA-256 digest: //p')"
    [[ "$signers" == "$CERTIFICATE" ]] || fail "$apk is signed by '$signers', not $CERTIFICATE"
    (cd "$output_dir" && shasum -a 256 "$(basename "$apk")" > "$(basename "$apk").sha256")
    echo "$apk"
}

case "${1:-} $#" in
    "certificate 1")
        require_password
        key_certificate
        ;;
    "check 1") check ;;
    "build 2") build "$2" ;;
    *) fail "usage: android-apk.sh certificate | check | build <version>" ;;
esac
