# Signs the staged binaries and compiles the installer: the one copy of those
# steps, for release-app.sh (which builds and stages first) and
# package-installer.sh (the signing machine, which builds nothing). Sourced
# after identity.sh. WINDOWS_SIGNING_THUMBPRINT names the certificate in the
# current user's store; empty packages unsigned.

TIMESTAMP_URL="${TIMESTAMP_URL:-http://timestamp.digicert.com}"
SIGN_THUMBPRINT="${WINDOWS_SIGNING_THUMBPRINT:-}"
ISCC_BIN=""
SIGNTOOL_BIN=""

resolve_iscc() {
    if command -v iscc > /dev/null; then
        command -v iscc
        return
    fi
    local candidate
    for candidate in "${ISCC:-}" "/c/Program Files (x86)/Inno Setup 6/ISCC.exe" "/c/Program Files/Inno Setup 6/ISCC.exe"; do
        [[ -n "$candidate" && -x "$candidate" ]] && { printf '%s' "$candidate"; return; }
    done
    fail "Inno Setup 6.5+ (ISCC.exe) not found — install it or set ISCC=<path>"
}

# On PATH only in a Developer Command Prompt; otherwise the newest SDK's.
resolve_signtool() {
    if command -v signtool > /dev/null; then
        command -v signtool
        return
    fi
    local newest
    newest="$(printf '%s\n' "/c/Program Files (x86)/Windows Kits/10/bin/"10.*/x64/signtool.exe | sort -V | tail -n 1)"
    [[ -x "$newest" ]] || fail "signtool (Windows SDK) not found"
    printf '%s' "$newest"
}

# Sets ISCC_BIN and, when a certificate is named, SIGNTOOL_BIN.
require_packaging_tools() {
    ISCC_BIN="$(resolve_iscc)"
    [[ -n "$SIGN_THUMBPRINT" ]] || return 0
    [[ "$SIGN_THUMBPRINT" =~ ^[0-9A-Fa-f]{40}$ ]] || fail "WINDOWS_SIGNING_THUMBPRINT is not a SHA-1 thumbprint"
    SIGNTOOL_BIN="$(resolve_signtool)"
}

# Trusted by Windows, and signed by exactly the named certificate.
require_signed() {
    local file="$1" signer
    run_windows_tool "$SIGNTOOL_BIN" verify /pa /q "$(windows_path "$file")" > /dev/null ||
        fail "$file does not verify after signing"
    signer="$(signer_thumbprint_of "$file")"
    [[ "${signer^^}" == "${SIGN_THUMBPRINT^^}" ]] ||
        fail "$file is signed by '${signer:-nobody}', not by $SIGN_THUMBPRINT"
}

# signtool's switches exist only in `/` form, so it runs through
# `run_windows_tool` — which means the file it signs must be handed over
# already converted, since it was the MSYS conversion that used to do that.
sign_file() {
    local file="$1" attempt
    # Three tries, as Inno makes for the files it signs: the timestamp server
    # drops a request now and then.
    for attempt in 1 2 3; do
        if run_windows_tool "$SIGNTOOL_BIN" sign /q /fd SHA256 /td SHA256 /tr "$TIMESTAMP_URL" \
            /sha1 "$SIGN_THUMBPRINT" "$(windows_path "$file")" > /dev/null; then
            require_signed "$file"
            return
        fi
        echo "  signing $(basename "$file"): try $attempt failed" >&2
        sleep 5
    done
    fail "signing $file failed"
}

# STAGING_DIR → $DISTRIBUTION_DIR/$APP_NAME-$SHORT_VERSION.exe, whose path it
# leaves in BUILT_EXE.
package_installer() {
    local name
    local -a sign_arguments=()
    if [[ -n "$SIGN_THUMBPRINT" ]]; then
        echo "==> Signing the binaries"
        for name in "$SERVICE_DLL" "$SERVICE_DLL_32" "$SERVICE_DLL_ARM64" "$FORWARDER_DLL" \
            "$SETTINGS_EXE" "arm64/$SETTINGS_EXE"; do
            sign_file "$STAGING_DIR/$name"
        done
        # Inno signs the uninstaller and Setup itself: the uninstaller is made
        # inside the compile, so nothing after it could reach that file.
        # `$q` and `$f` are Inno's, for a quote and the quoted file name.
        sign_arguments=(-DSigned "-Srelease=\$q$(windows_path "$SIGNTOOL_BIN")\$q sign /q /fd SHA256 /td SHA256 /tr $TIMESTAMP_URL /sha1 $SIGN_THUMBPRINT \$f")
    fi

    echo "==> Compiling the installer"
    mkdir -p "$DISTRIBUTION_DIR"
    run_windows_tool "$ISCC_BIN" -Q "-DAppVersion=$SHORT_VERSION" "-DDist=$(windows_path "$STAGING_DIR")" \
        "-DProductNameStringId=$PRODUCT_NAME_STRING_ID" "-O$(windows_path "$DISTRIBUTION_DIR")" \
        ${sign_arguments[@]+"${sign_arguments[@]}"} "$(windows_path "$INSTALLER_SCRIPT")" ||
        fail "iscc failed"
    BUILT_EXE="$DISTRIBUTION_DIR/$APP_NAME-$SHORT_VERSION.exe"
    [[ -f "$BUILT_EXE" ]] || fail "iscc produced no $BUILT_EXE"
    # The installer's own VERSIONINFO (the .iss VersionInfo* directives) is what
    # an installed copy verifies a downloaded package by.
    require_version_info "$BUILT_EXE"
    [[ -z "$SIGN_THUMBPRINT" ]] || require_signed "$BUILT_EXE"
}
