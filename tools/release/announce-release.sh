#!/usr/bin/env bash
# Announce a desktop release that has been published: point the website — and
# through it every installed copy — at its installers.
#
# Usage: announce-release.sh [--version <x.y.z>]
#
# This is the second half of the desktop release. The first half (the monthly
# cut, `.github/workflows/desktop-train.yml`, or a hotfix `make desktop-patch` →
# the hosted `*-build.yml` runs, via `tools/release/lib/desktop-release.sh`)
# stages each platform's installer on a DRAFT release, which no user can reach.
# Between the two halves beta testers use the build; `desktop-publish.yml`
# publishes the month's draft on the 5th (a patch is published by hand).
# Publishing is what fires `.github/workflows/desktop-announce.yml`, which runs
# this; `make desktop-announce` is the same thing by hand.
#
#   1. refuse while the release is still a draft — a manifest naming a draft
#      points every installed copy at a download that does not exist
#   2. for each platform's installer on the release: download it anonymously and
#      hash it, check the staged `.sha256` receipt against it, mirror both to
#      the R2 bucket behind dl.taigikeyboard.tw, and read the mirror back
#      anonymously — the website names the mirror, so the digest the Windows
#      manifest and the Linux site data publish has to be the one IT serves
#   3. write every platform's `_data/*_release.json` into the website repository
#      in one commit
#   4. wait until each live appcast serves what was written (macOS, Windows —
#      Linux has no appcast)
#   5. when the release carries a macOS package, output `macos_version` and
#      `macos_sha256` ($GITHUB_OUTPUT, else stdout) — the arguments of
#      `bump-cask.sh`, which the workflow runs next
#   6. for each Chrome Web Store zip the release carries (ChromeOS, the browser
#      extension), output `<package>_version` and `<package>_sha256` in Actions
#      — the arguments of `chrome-web-store.sh submit <package>`, which the
#      workflow runs after the cask; by hand it prints that command instead
#   7. in Actions, output `version` and `release_url` for the workflow's
#      status report on Discord, and `announcement` — the #announcements post
#      (each platform announced, the website's download link) a later step
#      sends; by hand it prints that text instead
#
# It runs anywhere with `gh`, `curl`, `python3`, the AWS CLI and the three R2_*
# credentials (`require_r2`) — everything it needs is on the release.
# Re-running it after a failure is the intended recovery.

set -euo pipefail

fail() {
    echo "error: $*" >&2
    exit 1
}

REPOSITORY_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

version=""
while [[ $# -gt 0 ]]; do
    case "$1" in
        --version)
            [[ $# -ge 2 ]] || { echo "error: --version needs x.y.z" >&2; exit 2; }
            version="$2"
            shift
            ;;
        *)
            echo "error: unknown argument '$1'" >&2
            echo "usage: announce-release.sh [--version <x.y.z>]" >&2
            exit 2
            ;;
    esac
    shift
done

# Empty unless --version was passed: the shared library then reads the desktop
# train's version out of the checkout.
SHORT_VERSION="$version"
[[ -z "$SHORT_VERSION" || "$SHORT_VERSION" =~ ^[0-9]+(\.[0-9]+)*$ ]] ||
    fail "version '$SHORT_VERSION' is not dotted integers — the update manifests reject suffixes"

# shellcheck source=lib/release-site.sh
source "$REPOSITORY_DIR/tools/release/lib/release-site.sh"
# The release object: its tag, its repository, the per-platform asset names and
# `release_sha256`. Its staging half (`desktop_release_preflight`,
# `stage_desktop_asset`) is the other script's; nothing here calls it.
# shellcheck source=lib/desktop-release.sh
source "$REPOSITORY_DIR/tools/release/lib/desktop-release.sh"

desktop_release_scratch_and_tools
require_r2

# ---------------------------------------------------------------------------
# The release has to be published before anything is said about it.
# ---------------------------------------------------------------------------

release_json="$(gh release view "$DESKTOP_TAG" --repo "$RELEASE_REPOSITORY" \
    --json isDraft,assets 2>&1)" ||
    fail "no release $DESKTOP_TAG in $RELEASE_REPOSITORY: $release_json"
# One read, both facts. Asset names come back one per line so a name is matched
# whole: `TaigiKeyboard-3.6.8.pkg` and `TaigiKeyboard-3.6.8.pkg.sha256` differ
# only by a suffix.
{
    read -r is_draft
    staged_assets="$(cat)"
} < <(printf '%s' "$release_json" | python3 -c '
import json, sys
release = json.load(sys.stdin)
print("true" if release["isDraft"] else "false")
print("\n".join(asset["name"] for asset in release["assets"]))')

[[ "$is_draft" == false ]] ||
    fail "$DESKTOP_TAG is still a draft — test what it holds, then publish it (gh release edit $DESKTOP_TAG --repo $RELEASE_REPOSITORY --draft=false); publishing runs this automatically"

# ---------------------------------------------------------------------------
# Per platform: the download the website is about to name has to work.
# ---------------------------------------------------------------------------

# A desktop release usually carries every installer, but one platform can lag,
# and announcing the platform that is there beats making it wait.
# `announced_labels` holds the same platforms by their DESKTOP_ASSET_ROWS label
# (the beta post's wording), for the #announcements post.
announced_platforms=()
announced_labels=()

# Sets ASSET_URL + ASSET_SHA256 and returns 0 when this platform's installer is
# on the release; returns 1 when it is not.
fetch_platform_asset() {
    local platform="$1" asset_name="$2"
    local asset_url downloaded

    if ! grep -qxF "$asset_name" <<< "$staged_assets"; then
        echo "==> $platform: no $asset_name on $DESKTOP_TAG — leaving its manifest alone"
        return 1
    fi

    asset_url="https://github.com/$RELEASE_REPOSITORY/releases/download/$DESKTOP_TAG/$asset_name"
    downloaded="$RELEASE_TEMP_DIR/$asset_name"

    echo "==> $platform: reading $asset_name back without credentials"
    # Anonymously, because that is how every user and every installed copy will
    # reach it — an authenticated check cannot tell a public URL from a private
    # one, which is how the first version of this shipped pointing at a private
    # repository. Whole, because the digest the Windows manifest publishes has to
    # be the one this URL serves. GitHub can take a moment to serve a freshly
    # published asset, so an unreachable one is retried.
    anonymous_download_retrying "$asset_url" "$downloaded" ||
        fail "$asset_url is not anonymously reachable — is $RELEASE_REPOSITORY public, and did the publish finish?"

    ASSET_SHA256="$(release_sha256 "$downloaded")"
    [[ "$ASSET_SHA256" =~ ^[0-9a-f]{64}$ ]] || fail "cannot hash the download from $asset_url"
    echo "  sha256 $ASSET_SHA256"

    # The staged receipt, checked against the installer by mirror_asset.
    # Every `|| fail` below is load-bearing: this function runs as an `if`
    # condition, where `set -e` does not stop it.
    local receipt="$downloaded.sha256"
    anonymous_download "$asset_url.sha256" "$receipt" ||
        fail "$asset_url.sha256 is not anonymously reachable — staging attaches one beside every installer"

    mirror_asset "$downloaded" "$receipt" "$asset_name" "$ASSET_SHA256" "$R2_PREFIX"

    ASSET_URL="$DOWNLOAD_BASE_URL/$asset_name"
    announced_platforms+=("$platform")
    local row
    for row in "${DESKTOP_ASSET_ROWS[@]}"; do
        [[ "${row%%|*}" != "$asset_name" ]] || announced_labels+=("${row#*|}")
    done
}

# The site data the website renders its appcast and download buttons from.
# `sha256` is for the unsigned channels (Windows, Linux): an unsigned download
# has nothing else to be held against, while a package carries Apple's own
# signature, so it is dropped when no digest is passed.
site_release_json() {
    python3 -c '
import json, sys
version, tag, download_url, page_url, digest = sys.argv[1:6]
release = {"version": version, "tag": tag, "downloadURL": download_url}
if digest:
    release["sha256"] = digest
release["releasePageURL"] = page_url
print(json.dumps(release, indent=2))
' "$SHORT_VERSION" "$DESKTOP_TAG" "$1" "$RELEASE_PAGE_URL" "${2:-}"
}

declare -a site_files=()
declare -a macos_manifest_fields=() windows_manifest_fields=()

# Each platform's results are bound as soon as they are produced: the fetch
# reports through globals, and two calls sharing them must not depend on order.
if fetch_platform_asset macOS "$MACOS_ASSET"; then
    macos_url="$ASSET_URL"
    macos_sha256="$ASSET_SHA256"
    site_files+=("$MACOS_SITE_PATH" "$(site_release_json "$macos_url")")
    macos_manifest_fields=("version=$SHORT_VERSION" "packageURL=$macos_url")
fi
if fetch_platform_asset Windows "$WINDOWS_ASSET"; then
    windows_url="$ASSET_URL"
    windows_sha256="$ASSET_SHA256"
    site_files+=("$WINDOWS_SITE_PATH" "$(site_release_json "$windows_url" "$windows_sha256")")
    windows_manifest_fields=(
        "version=$SHORT_VERSION" "packageURL=$windows_url" "packageSHA256=$windows_sha256"
    )
fi

# No manifest to wait for: nothing installed polls for a Linux package, and the
# Chrome Web Store updates the ChromeOS input method and the browser extension.
# Their data still matters: the landing page's rows show the version.
# One triple per format: platform label (log lines; ChromeOS and Extension also
# pick the store submission's hash below), asset name, site data path.
for unpolled_format in \
    "Linux|$LINUX_ASSET|$LINUX_SITE_PATH" \
    "Linux-arm64|$LINUX_ARM64_ASSET|$LINUX_ARM64_SITE_PATH" \
    "Fedora|$LINUX_RPM_ASSET|$LINUX_RPM_SITE_PATH" \
    "Fedora-aarch64|$LINUX_RPM_ARM64_ASSET|$LINUX_RPM_ARM64_SITE_PATH" \
    "Arch|$LINUX_ARCH_ASSET|$LINUX_ARCH_SITE_PATH" \
    "ChromeOS|$CHROMEOS_ASSET|$CHROMEOS_SITE_PATH" \
    "Extension|$EXTENSION_ASSET|$EXTENSION_SITE_PATH"; do
    IFS='|' read -r label asset site_path <<< "$unpolled_format"
    if fetch_platform_asset "$label" "$asset"; then
        site_files+=("$site_path" "$(site_release_json "$ASSET_URL" "$ASSET_SHA256")")
        case "$label" in
            ChromeOS) chromeos_sha256="$ASSET_SHA256" ;;
            Extension) extension_sha256="$ASSET_SHA256" ;;
        esac
    fi
done

[[ ${#site_files[@]} -gt 0 ]] ||
    fail "$DESKTOP_TAG carries none of ${DESKTOP_ASSETS[*]} — there is nothing to announce"

# ---------------------------------------------------------------------------
# Only now announce it. A manifest published before its download is reachable
# points every installed copy at a 404.
# ---------------------------------------------------------------------------

echo "==> Publishing the release data for ${announced_platforms[*]}"
commit_site_files "chore: desktop release -> $SHORT_VERSION (${announced_platforms[*]})" "${site_files[@]}"

[[ ${#macos_manifest_fields[@]} -eq 0 ]] ||
    wait_for_manifest "$MACOS_MANIFEST_URL" "${macos_manifest_fields[@]}"
[[ ${#windows_manifest_fields[@]} -eq 0 ]] ||
    wait_for_manifest "$WINDOWS_MANIFEST_URL" "${windows_manifest_fields[@]}"

# Written last: only once the whole announcement succeeded, and only with a
# macOS package.
if [[ -n "${macos_sha256:-}" ]]; then
    printf 'macos_version=%s\nmacos_sha256=%s\n' "$SHORT_VERSION" "$macos_sha256" >> "${GITHUB_OUTPUT:-/dev/stdout}"
fi
if [[ -n "${GITHUB_OUTPUT:-}" && -n "${chromeos_sha256:-}" ]]; then
    printf 'chromeos_version=%s\nchromeos_sha256=%s\n' "$SHORT_VERSION" "$chromeos_sha256" >> "$GITHUB_OUTPUT"
fi
if [[ -n "${GITHUB_OUTPUT:-}" && -n "${extension_sha256:-}" ]]; then
    printf 'extension_version=%s\nextension_sha256=%s\n' "$SHORT_VERSION" "$extension_sha256" >> "$GITHUB_OUTPUT"
fi

# The #announcements post: one bullet per platform announced above.
website_download_url="https://taigikeyboard.tw/#download"
announcement="**$RELEASE_TITLE is out**"
for label in "${announced_labels[@]}"; do
    announcement+=$'\n'"- $label"
done
announcement+=$'\n\n'"Download: $website_download_url"

if [[ -n "${GITHUB_OUTPUT:-}" ]]; then
    printf 'version=%s\nrelease_url=%s\n' "$SHORT_VERSION" "$RELEASE_PAGE_URL" >> "$GITHUB_OUTPUT"
    printf 'announcement<<ANNOUNCEMENT_EOF\n%s\nANNOUNCEMENT_EOF\n' "$announcement" >> "$GITHUB_OUTPUT"
fi

echo ""
echo "✓ announced $SHORT_VERSION for ${announced_platforms[*]}"
echo "  release   $RELEASE_PAGE_URL"
echo "  website   $website_download_url"
if [[ -z "${GITHUB_OUTPUT:-}" ]]; then
    echo ""
    echo "  The #announcements post (not sent by hand):"
    printf '%s\n' "$announcement" | sed 's/^/    /'
fi
if [[ -z "${GITHUB_OUTPUT:-}" && -n "${chromeos_sha256:-}${extension_sha256:-}" ]]; then
    echo ""
    echo "  Submit to the Chrome Web Store (CWS_* variables:"
    echo "  docs/architecture/chromeos-release.md § Upload):"
    [[ -z "${chromeos_sha256:-}" ]] ||
        echo "    tools/release/chrome-web-store.sh submit chromeos $SHORT_VERSION $chromeos_sha256"
    [[ -z "${extension_sha256:-}" ]] ||
        echo "    tools/release/chrome-web-store.sh submit extension $SHORT_VERSION $extension_sha256"
fi
