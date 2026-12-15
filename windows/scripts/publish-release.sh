#!/usr/bin/env bash
# Stage a built Windows installer (roadmap W8) on this version's DRAFT desktop
# release — one release per desktop version in this repository, holding both
# platforms' installers (`tools/release/lib/desktop-release.sh`).
#
#   bash windows/scripts/publish-release.sh [--installer <path>]
#
# NOTHING HERE REACHES A USER. The release is a draft: no tag, no public
# download. The maintainer downloads what was staged, tests it, publishes the
# release by hand, and then `tools/release/announce-release.sh` (`make
# desktop-announce`) writes `_data/windows_release.json` and waits for the live
# `appcast/windows.json` — the manifest every installed copy polls
# (windows/updates/README.md).
#
# An installer without a trusted Authenticode signature is refused: a signed
# installed copy would refuse it too.

set -euo pipefail
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/lib/identity.sh"
# shellcheck source=../../tools/release/lib/desktop-release.sh
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/../../tools/release/lib/desktop-release.sh"

installer_path=""
while [[ $# -gt 0 ]]; do
    case "$1" in
        --installer)
            [[ $# -ge 2 ]] || { echo "error: --installer needs a path" >&2; exit 2; }
            installer_path="$2"
            shift
            ;;
        *)
            echo "error: unknown argument '$1'" >&2
            echo "usage: publish-release.sh [--installer <path>]" >&2
            exit 2
            ;;
    esac
    shift
done

# The shared half first, so a dirty tree or an unreachable GitHub API stops
# before signtool is asked anything.
desktop_release_preflight
[[ -n "$installer_path" ]] || installer_path="$DISTRIBUTION_DIR/$WINDOWS_ASSET"
[[ -f "$installer_path" ]] || fail "no installer at $installer_path — run 'make windows-release' first"
INSTALLER_NAME="$(basename "$installer_path")"
installer_path="$(cd "$(dirname "$installer_path")" && pwd)/$INSTALLER_NAME"

echo "==> Verifying the installer is publishable"
[[ "$INSTALLER_NAME" == "$WINDOWS_ASSET" ]] ||
    fail "$INSTALLER_NAME is not the release name for $SHORT_VERSION (a -dirty build is not publishable)"
# Staging needs a digest and PowerShell's file metadata; the announcement's
# tools (curl, python3) are `tools/release/announce-release.sh`'s problem, and it can
# run on either machine.
for tool in sha256sum powershell.exe signtool; do
    command -v "$tool" > /dev/null || fail "$tool is not on PATH"
done
run_windows_tool signtool verify /pa /q "$(windows_path "$installer_path")" > /dev/null ||
    fail "$INSTALLER_NAME carries no Authenticode signature Windows trusts — the in-app updater would refuse it"
# What installed copies check the download against
# (taigi-windows-update::verify::admit): all of them the digest staged beside
# the installer; a signed copy also its signer, this product and this version.
# When the release certificate is named, this asks for more than a copy does:
# signed by exactly that certificate.
require_version_info "$installer_path"
if [[ -n "${WINDOWS_SIGNING_THUMBPRINT:-}" ]]; then
    signer="$(signer_thumbprint_of "$installer_path")"
    [[ "${signer^^}" == "${WINDOWS_SIGNING_THUMBPRINT^^}" ]] ||
        fail "$INSTALLER_NAME is signed by '${signer:-nobody}', not the release certificate $WINDOWS_SIGNING_THUMBPRINT"
else
    echo "  note: WINDOWS_SIGNING_THUMBPRINT is not set — the signer is trusted but not pinned to the release certificate"
fi

ensure_desktop_draft
stage_desktop_asset "$installer_path"
desktop_draft_summary Windows
