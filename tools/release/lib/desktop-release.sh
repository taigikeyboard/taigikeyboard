#!/usr/bin/env bash
# The GitHub release a desktop version is staged into, shared by
# macos/scripts/publish-release.sh and windows/scripts/publish-release.sh.
# Sourced, not executed, AFTER the platform identity library (`fail`,
# `REPOSITORY_DIR`, `SHORT_VERSION`). The release scripts source it for
# `release_sha256` alone. Why the release lives here rather than on the website
# repository: `docs/architecture/macos-release.md` § Publishing the package.
#
# One desktop version is ONE release, tagged `desktop-<version>`, holding every
# platform's installer. They are built on different hosted runners at
# different times — the package once Apple has notarized it, the installer, the
# Linux packages, the ChromeOS and browser extension zips — so `stage-desktop.sh` creates the draft
# and each runner attaches its assets.
#
# That release is a DRAFT until a person publishes it. A draft has no public
# asset URL and no git tag, so nothing here reaches a user: the maintainer
# downloads the artifacts from the draft, tests them, and publishes by hand.
# `tools/release/announce-release.sh` is the other half — it runs after that manual
# publish and is what tells the website and every installed copy.
RELEASE_REPOSITORY="taigikeyboard/taigikeyboard"
# The platform identity libraries set SHORT_VERSION from their own project file;
# `tools/release/announce-release.sh` has no platform library, and PlistBuddy does not
# exist on the Windows box, so the fallback reads `windows/Cargo.toml` — the
# other file `make version-desktop` writes, held equal to the plist by
# `release_notes.py check-versions --train desktop`.
SHORT_VERSION="${SHORT_VERSION:-$(awk '
    /^\[workspace\.package\]/ { inside = 1; next }
    inside && /^\[/ { exit }
    inside && /^version *=/ { gsub(/[" ]/, "", $3); print $3; exit }
' "$REPOSITORY_DIR/windows/Cargo.toml" | tr -d '\r')}"
DESKTOP_TAG="desktop-$SHORT_VERSION"
# Valid only once the release is published: a draft has no tag for this URL to
# name, which is why staging prints the API's own draft URL instead.
RELEASE_PAGE_URL="https://github.com/$RELEASE_REPOSITORY/releases/tag/$DESKTOP_TAG"
# Both platforms on one page, because both are on one release. The title says
# the version; which platform an asset is for is what the asset is named.
RELEASE_TITLE="TaigiKeyboard Desktop $SHORT_VERSION"

# What each platform puts on the release. One name each, read by every script
# that writes the file (`release-app.sh`), stages it (`publish-release.sh`) or
# looks for it (`announce-release.sh`), so the three cannot drift — a name the
# announcement does not recognise reads as "that platform was never staged"
# rather than as an error. A throwaway build appends its qualifier to the stem.
MACOS_ASSET="TaigiKeyboard-$SHORT_VERSION.pkg"
WINDOWS_ASSET="TaigiKeyboard-$SHORT_VERSION.exe"
# Each Linux format in its own distribution's file-name convention, which is
# what `linux/Makefile`'s `deb` / `rpm` / `arch` targets write: Debian
# (name_version_arch.deb), Fedora (name-version-release.arch.rpm), Arch
# (name-version-rel-arch.pkg.tar.zst). The `.deb` and `.rpm` come in x86_64 and
# arm64, each named by its format's own architecture field (Debian `arm64`, RPM
# `aarch64`); Arch is x86_64 only (docs/architecture/linux-arm64-roadmap.md).
LINUX_ASSET="taigikeyboard_${SHORT_VERSION}_amd64.deb"
LINUX_ARM64_ASSET="taigikeyboard_${SHORT_VERSION}_arm64.deb"
LINUX_RPM_ASSET="taigikeyboard-${SHORT_VERSION}-1.x86_64.rpm"
LINUX_RPM_ARM64_ASSET="taigikeyboard-${SHORT_VERSION}-1.aarch64.rpm"
LINUX_ARCH_ASSET="taigikeyboard-${SHORT_VERSION}-1-x86_64.pkg.tar.zst"
# The ChromeOS input method's Chrome Web Store package, built by
# `.github/workflows/chromeos-build.yml` (`make -C web chromeos`); the store,
# not this release, is how users install it (docs/architecture/chromeos-release.md).
CHROMEOS_ASSET="TaigiKeyboard-$SHORT_VERSION-chromeos.zip"
# The browser extension's Chrome Web Store package, built by
# `.github/workflows/extension-build.yml` (`make -C web extension`); the store
# installs and updates it too (docs/architecture/browser-extension.md § Release).
EXTENSION_ASSET="TaigiKeyboard-$SHORT_VERSION-extension.zip"
# A Chrome Web Store package's (chromeos | extension) asset name.
web_package_asset() {
    case "$1" in
        chromeos) echo "$CHROMEOS_ASSET" ;;
        extension) echo "$EXTENSION_ASSET" ;;
        *) fail "unknown Chrome Web Store package '$1'" ;;
    esac
}
# Every installer a full release carries (a patch carries a subset), one
# "<asset>|<label>" row each: the label is what the beta's Discord post, its job
# summary and the release's #announcements post call it.
DESKTOP_ASSET_ROWS=(
    "$MACOS_ASSET|macOS"
    "$WINDOWS_ASSET|Windows"
    "$LINUX_ASSET|Linux (.deb)"
    "$LINUX_ARM64_ASSET|Linux arm64 (.deb)"
    "$LINUX_RPM_ASSET|Fedora (.rpm)"
    "$LINUX_RPM_ARM64_ASSET|Fedora aarch64 (.rpm)"
    "$LINUX_ARCH_ASSET|Arch"
    "$CHROMEOS_ASSET|ChromeOS"
    "$EXTENSION_ASSET|Browser extension"
)
DESKTOP_ASSETS=("${DESKTOP_ASSET_ROWS[@]%%|*}")

# A file's SHA-256 as lowercase hex, on either host: macOS ships `shasum`, Git
# Bash on the Windows box ships `sha256sum`. It is what the Windows manifest
# publishes and what every installed copy hashes a download to
# (`taigi-windows-update::verify::file_sha256`).
release_sha256() {
    if command -v sha256sum > /dev/null; then
        sha256sum "$1" | cut -d' ' -f1
    else
        shasum -a 256 "$1" | cut -d' ' -f1
    fi
}

# Everything a publish needs to be true before it builds any evidence about the
# package, so a dirty tree fails in a second rather than after Gatekeeper
# assessment or a signtool round trip. Sets, for the rest of the publish:
#
#   RELEASE_TEMP_DIR     scratch, removed on exit — put platform temporaries
#                        here rather than setting a second EXIT trap, which
#                        would replace this one
#   DESKTOP_SOURCE_COMMIT  the commit the tag names
#   DESKTOP_NOTES_FILE     the release body, generated by GitHub for that commit
desktop_release_preflight() {
    desktop_release_scratch_and_tools
    # The update manifest only accepts dotted integers — its checker rejects
    # anything with a suffix as malformed, and does so silently, so a
    # `3.6.5-beta` here would publish a release every installed copy quietly
    # refuses to read.
    [[ "$SHORT_VERSION" =~ ^[0-9]+(\.[0-9]+)*$ ]] ||
        fail "version '$SHORT_VERSION' is not dotted integers — the update manifest rejects suffixes"

    _resolve_source_commit
    _write_release_notes
}

# The scratch directory both halves put temporaries in, and the tool both need.
# One EXIT trap for the whole run: a second one anywhere would replace it.
desktop_release_scratch_and_tools() {
    RELEASE_TEMP_DIR="$(mktemp -d)"
    trap 'rm -rf "$RELEASE_TEMP_DIR"' EXIT

    command -v gh > /dev/null || fail "the GitHub CLI (gh) is not installed"
    gh auth status > /dev/null 2>&1 || fail "gh is not authenticated — run 'gh auth login'"
}

# A release created here creates a real git tag on a real commit, which the
# publish to the website repository never did — so the checkout has to be one
# that everybody else can see, and has to be exactly what was built. It need not
# be `main`'s tip: `main` may move between the two platforms' publishes, and
# requiring the tip would strand the second machine.
_resolve_source_commit() {
    DESKTOP_SOURCE_COMMIT="$(git -C "$REPOSITORY_DIR" rev-parse HEAD)" ||
        fail "$REPOSITORY_DIR is not a git checkout"
    [[ -z "$(git -C "$REPOSITORY_DIR" status --porcelain --ignore-submodules=none)" ]] ||
        fail "the working tree is dirty — a release tag must name a commit that is exactly what was built"
    git -C "$REPOSITORY_DIR" fetch --quiet origin main ||
        fail "cannot reach origin — the tag would name a commit nobody else has"
    git -C "$REPOSITORY_DIR" merge-base --is-ancestor "$DESKTOP_SOURCE_COMMIT" FETCH_HEAD ||
        fail "HEAD (${DESKTOP_SOURCE_COMMIT:0:7}) is not on origin/main — push it before publishing"
}

# GitHub's generated notes: every pull request merged between the previous
# published desktop release and the commit the tag names, with its author, plus
# new contributors and a compare link. Nobody hand-writes desktop notes
# (docs/architecture/release-automation-roadmap.md D2). The previous tag is
# named explicitly because the repository's latest release may be a `mobile-*`
# one, which GitHub would otherwise start from. The same inputs give the same
# body on every machine that stages a platform.
_write_release_notes() {
    DESKTOP_NOTES_FILE="$RELEASE_TEMP_DIR/release-notes.md"
    generated_release_notes "$DESKTOP_SOURCE_COMMIT" > "$DESKTOP_NOTES_FILE"
    # The release page is the download page the update manifest links to, and
    # SignPath asks for the term "Code signing policy" on it.
    printf '\n[Code signing policy](https://taigikeyboard.tw/codesigning.html)\n' >> "$DESKTOP_NOTES_FILE"
}

# The newest PUBLISHED desktop-* release's tag — where the generated notes and
# the train's empty-month check start. Named explicitly because the
# repository's latest release may be a `mobile-*` one.
previous_desktop_tag() {
    local previous_tag
    previous_tag="$(gh release list --repo "$RELEASE_REPOSITORY" --exclude-drafts --limit 100 \
        --json tagName --jq '[.[] | select(.tagName | startswith("desktop-"))][0].tagName // empty')" ||
        fail "cannot list $RELEASE_REPOSITORY's releases to find the previous desktop release"
    [[ -n "$previous_tag" ]] ||
        fail "no published desktop-* release to start the generated notes from"
    printf '%s\n' "$previous_tag"
}

# GitHub's generated body for DESKTOP_TAG at commit $1, since the previous
# published desktop release ($2 when the caller already looked it up). Called
# directly by its users' redirections, never in a command substitution, so
# `fail` stops the script.
generated_release_notes() {
    local commit="$1" previous_tag="${2:-}" body
    [[ -n "$previous_tag" ]] || previous_tag="$(previous_desktop_tag)" || exit 1
    body="$(gh api --method POST "repos/$RELEASE_REPOSITORY/releases/generate-notes" \
        -f tag_name="$DESKTOP_TAG" \
        -f target_commitish="$commit" \
        -f previous_tag_name="$previous_tag" \
        --jq .body)" ||
        fail "GitHub could not generate release notes for $DESKTOP_TAG since $previous_tag"
    [[ -n "$body" ]] ||
        fail "GitHub generated empty release notes for $DESKTOP_TAG since $previous_tag"
    printf '%s\n' "$body"
}

# Start this version's draft afresh on the checked-out commit: a previous draft
# for it goes (every staging run builds every half from one commit — USER
# 2026-09-10), a PUBLISHED release is refused, then the draft is created. What
# `stage-desktop.sh` and `desktop-train.yml` both do before any half attaches.
reset_desktop_draft() {
    case "$(desktop_release_state)" in
        draft)
            echo "  removing the previous draft — every run stages every half afresh"
            gh release delete "$DESKTOP_TAG" --repo "$RELEASE_REPOSITORY" --yes ||
                fail "cannot remove the existing draft $DESKTOP_TAG"
            ;;
        published)
            fail "$DESKTOP_TAG is already published — it cannot be re-cut. Bump to the next version (make version-desktop) and stage that"
            ;;
        absent) ;;
        *) exit 1 ;;
    esac
    desktop_release_preflight
    ensure_desktop_draft
}

# draft | published | absent for DESKTOP_TAG. A read GitHub did not answer with
# "not found" fails rather than reading as absent.
desktop_release_state() {
    local state
    if state="$(gh release view "$DESKTOP_TAG" --repo "$RELEASE_REPOSITORY" --json isDraft --jq '.isDraft|tostring' 2>&1)"; then
        [[ "$state" == true ]] && echo draft || echo published
    else
        _require_absent "$state" "release $DESKTOP_TAG in $RELEASE_REPOSITORY"
        echo absent
    fi
}

# Fails unless the draft carries every installer of the named platforms
# (macos | windows | linux | chromeos | extension) and each one's `.sha256`. Run after every
# half reported success: a run that reports success and attaches nothing is
# exactly what happened the first time staging drove a second machine.
require_staged_assets() {
    local platform asset name
    local -a expected=()
    for platform in "$@"; do
        case "$platform" in
            macos) expected+=("$MACOS_ASSET") ;;
            windows) expected+=("$WINDOWS_ASSET") ;;
            linux) expected+=("$LINUX_ASSET" "$LINUX_ARM64_ASSET" "$LINUX_RPM_ASSET"
                              "$LINUX_RPM_ARM64_ASSET" "$LINUX_ARCH_ASSET") ;;
            chromeos) expected+=("$CHROMEOS_ASSET") ;;
            extension) expected+=("$EXTENSION_ASSET") ;;
            *) fail "unknown platform '$platform'" ;;
        esac
    done
    _read_staged_asset_names || fail "the draft $DESKTOP_TAG is gone"
    for asset in "${expected[@]}"; do
        for name in "$asset" "$asset.sha256"; do
            grep -qxF "$name" <<< "$STAGED_ASSET_NAMES" ||
                fail "every half reported success but $name is not on the draft $DESKTOP_TAG — read the build logs"
        done
    done
    echo "✓ ${expected[*]} staged on the draft $DESKTOP_TAG"
}

# Put one platform's installer on this version's DRAFT release, creating the
# draft if this is the first platform to run, and prove the bytes GitHub now
# holds are the bytes that were built.
#
# Nothing here is public: a draft is visible only to people who can write this
# repository, and it has no `releases/download/<tag>/<name>` URL for anyone to
# find. The read-back is therefore authenticated — the anonymous proof is
# `tools/release/announce-release.sh`'s job, after the draft is published.
#
# Alongside the installer goes `<installer>.sha256`, the digest of what was
# staged: on Windows, where releases are unsigned, it is what a user can check a
# manual download against, and `windows-release.md` promises every release
# publishes one.
#
# The caller opens the draft first — `ensure_desktop_draft` or
# `join_desktop_draft` — which leaves STAGED_ASSET_NAMES set.
stage_desktop_asset() {
    local asset_path="$1"
    local asset_name local_sha256 receipt
    asset_name="$(basename "$asset_path")"
    local_sha256="$(release_sha256 "$asset_path")"
    receipt="$RELEASE_TEMP_DIR/$asset_name.sha256"
    printf '%s  %s\n' "$local_sha256" "$asset_name" > "$receipt"

    if grep -qxF "$asset_name" <<< "$STAGED_ASSET_NAMES"; then
        echo "==> $asset_name is already on $DESKTOP_TAG — verifying it"
        # The receipt may be missing if a previous run died between the two
        # uploads; upload it only when it is not there, so a staged digest is
        # never quietly rewritten.
        grep -qxF "$asset_name.sha256" <<< "$STAGED_ASSET_NAMES" ||
            gh release upload "$DESKTOP_TAG" "$receipt" --repo "$RELEASE_REPOSITORY"
    else
        echo "==> Attaching $asset_name to the draft $DESKTOP_TAG"
        # No --clobber anywhere in this flow: it deletes before it uploads, so a
        # failure part-way leaves nothing where an asset used to be.
        gh release upload "$DESKTOP_TAG" "$asset_path" "$receipt" --repo "$RELEASE_REPOSITORY"
    fi

    _verify_staged_asset "$asset_name" "$local_sha256"
}

# This version's draft on the commit being staged, created empty when no
# platform has staged yet, an existing tag or draft moved onto that commit —
# what the run that owns the draft does (`stage-desktop.sh`, the Windows box).
# Leaves STAGED_ASSET_NAMES set.
ensure_desktop_draft() {
    _align_release_with_commit
    # Called directly, not in a command substitution: `fail` inside one exits
    # only the subshell, so a network error would have gone on to create a
    # second release. "No release" and "a release holding nothing yet" are also
    # different states — the second must not take the create path.
    _read_staged_asset_names && return 0

    echo "==> Creating draft release $DESKTOP_TAG in $RELEASE_REPOSITORY"
    # --draft: no tag, no public download, nothing announced. --target is what
    # the tag will name when a person publishes it — a full SHA, never a branch,
    # so the tag cannot end up on whatever main has moved to by then.
    gh release create "$DESKTOP_TAG" \
        --repo "$RELEASE_REPOSITORY" \
        --draft \
        --target "$DESKTOP_SOURCE_COMMIT" \
        --title "$RELEASE_TITLE" \
        --notes-file "$DESKTOP_NOTES_FILE" > /dev/null ||
        fail "cannot create the draft $DESKTOP_TAG"
    STAGED_ASSET_NAMES=""
}

# The draft a hosted half attaches to: it must exist, still be a draft and
# target DESKTOP_SOURCE_COMMIT. Never creates or moves anything — on a runner,
# a draft on another commit belongs to a newer staging run. Leaves
# STAGED_ASSET_NAMES set.
join_desktop_draft() {
    local state is_draft target
    state="$(gh release view "$DESKTOP_TAG" --repo "$RELEASE_REPOSITORY" \
        --json isDraft,targetCommitish --jq '(.isDraft|tostring) + " " + .targetCommitish' 2>&1)" ||
        fail "no draft $DESKTOP_TAG to join: $state — stage-desktop.sh creates it before dispatching the builds"
    read -r is_draft target <<< "$state"
    [[ "$is_draft" == true ]] ||
        fail "$DESKTOP_TAG is already published — an asset added now would be public with no test"
    [[ "$target" == "$DESKTOP_SOURCE_COMMIT" ]] ||
        fail "the $DESKTOP_TAG draft targets $target, not $DESKTOP_SOURCE_COMMIT — another staging run owns it; re-run stage-desktop.sh"
    _read_staged_asset_names || fail "the draft $DESKTOP_TAG vanished while it was read"
    echo "  joining the draft $DESKTOP_TAG on ${DESKTOP_SOURCE_COMMIT:0:7}"
}

# Sets STAGED_ASSET_NAMES to the names already on the draft, one per line, and
# returns non-zero when there is no release yet. A failed `gh release view`
# means "no such release" only when GitHub said so: a rate limit, an expired
# token or a network fault read as one would take the create path and make a
# second release, reporting the wrong problem.
_read_staged_asset_names() {
    local result
    if result="$(gh release view "$DESKTOP_TAG" --repo "$RELEASE_REPOSITORY" \
        --json assets --jq '.assets[].name' 2>&1)"; then
        STAGED_ASSET_NAMES="$result"
        return 0
    fi
    _require_absent "$result" "release $DESKTOP_TAG in $RELEASE_REPOSITORY"
    STAGED_ASSET_NAMES=""
    return 1
}

# GitHub said "not there", rather than "I could not tell you". Anything else —
# a rate limit, an expired token, a network fault — must stop the run rather
# than read as permission to create, publish or overwrite.
_require_absent() {
    local result="$1" what="$2"
    [[ "$result" == *"release not found"* || "$result" == *"HTTP 404"* || "$result" == *"Not Found"* ]] ||
        fail "cannot read $what: $result"
}

# Point everything that already exists for this version at the commit being
# staged. Re-staging is the normal case — a fix, a second attempt, the other
# platform running a day later — so a version that has already been tagged or
# drafted is moved rather than refused. Two things can exist:
#
#   a draft   — no tag yet, only `targetCommitish`, which GitHub resolves into a
#               tag when a person publishes it. Editable while it is a draft.
#   a git tag — from a hand-push, or from a release published earlier. `gh
#               release create` silently ignores --target once it exists, so it
#               is moved through the git refs API instead.
#
# The one case that is refused rather than moved is a release that has already
# been PUBLISHED: its installers are downloadable, so moving its tag would
# rewrite what a version people already have means, and adding an asset to it
# would go public without a test. Both halves say so and stop.
_align_release_with_commit() {
    _align_tag_with_commit
    _align_draft_with_commit
}

_align_tag_with_commit() {
    local tagged
    tagged="$(desktop_tag_commit)"
    [[ -n "$tagged" && "$tagged" != "$DESKTOP_SOURCE_COMMIT" ]] || return 0

    echo "  $DESKTOP_TAG names ${tagged:0:7}; moving it to ${DESKTOP_SOURCE_COMMIT:0:7}"
    # --force, because this is a deliberate move of a tag whose release has not
    # been published — the published case never reaches here.
    gh api "repos/$RELEASE_REPOSITORY/git/refs/tags/$DESKTOP_TAG" \
        -X PATCH -F force=true -f "sha=$DESKTOP_SOURCE_COMMIT" --jq .object.sha > /dev/null ||
        fail "cannot move the tag $DESKTOP_TAG onto ${DESKTOP_SOURCE_COMMIT:0:7}"
}

# The commit this version's tag names, or nothing when there is no tag yet.
desktop_tag_commit() {
    local reference object_sha object_type
    if ! reference="$(gh api "repos/$RELEASE_REPOSITORY/git/ref/tags/$DESKTOP_TAG" \
        --jq '.object.sha + " " + .object.type' 2>&1)"; then
        _require_absent "$reference" "the tag $DESKTOP_TAG in $RELEASE_REPOSITORY"
        return 0
    fi

    read -r object_sha object_type <<< "$reference"
    # An annotated tag points at a tag object, which points at the commit.
    if [[ "$object_type" == "tag" ]]; then
        object_sha="$(gh api "repos/$RELEASE_REPOSITORY/git/tags/$object_sha" --jq .object.sha)" ||
            fail "cannot dereference the annotated tag $DESKTOP_TAG"
    fi
    printf '%s\n' "$object_sha"
}

_align_draft_with_commit() {
    local state target is_draft
    if ! state="$(gh release view "$DESKTOP_TAG" --repo "$RELEASE_REPOSITORY" \
        --json isDraft,targetCommitish --jq '(.isDraft|tostring) + " " + .targetCommitish' 2>&1)"; then
        # A read that merely failed must not read as "no release yet" — the
        # upload below would then add an asset to a release that may already be
        # published, which is the one thing this flow exists to prevent.
        _require_absent "$state" "release $DESKTOP_TAG in $RELEASE_REPOSITORY"
        return 0
    fi
    read -r is_draft target <<< "$state"

    [[ "$is_draft" == true ]] ||
        fail "$DESKTOP_TAG is already published — published releases are immutable. Cut a new version"
    [[ "$target" != "$DESKTOP_SOURCE_COMMIT" ]] || return 0

    echo "  the draft targets '$target'; pointing it at ${DESKTOP_SOURCE_COMMIT:0:7}"
    # A branch name here would tag whatever that branch points at on publish
    # day, so the target is always rewritten to a full SHA. The body follows
    # it: the generated notes list the pull requests up to this commit.
    gh release edit "$DESKTOP_TAG" --repo "$RELEASE_REPOSITORY" \
        --target "$DESKTOP_SOURCE_COMMIT" --notes-file "$DESKTOP_NOTES_FILE" > /dev/null ||
        fail "cannot point the draft $DESKTOP_TAG at ${DESKTOP_SOURCE_COMMIT:0:7}"
}

# Authenticated, because a draft has no anonymous URL to read — but still a
# whole download, because "GitHub holds these bytes" and "the upload landed
# whole" are different facts. The maintainer is about to test what this proves.
_verify_staged_asset() {
    local asset_name="$1" local_sha256="$2"
    local download_dir="$RELEASE_TEMP_DIR/staged"
    local staged_sha256

    echo "==> Reading the staged asset back"
    rm -rf "$download_dir"
    mkdir -p "$download_dir"
    gh release download "$DESKTOP_TAG" \
        --repo "$RELEASE_REPOSITORY" \
        --pattern "$asset_name" \
        --dir "$download_dir" ||
        fail "cannot read $asset_name back from the draft $DESKTOP_TAG"
    staged_sha256="$(release_sha256 "$download_dir/$asset_name")"
    [[ "$staged_sha256" == "$local_sha256" ]] ||
        fail "$DESKTOP_TAG holds $asset_name as $staged_sha256, but this build is $local_sha256 — either the upload did not land whole, or that name was staged from a different build; a staged asset is never replaced, so delete the draft and stage again"
    echo "  sha256 $staged_sha256"
}

# What is left to do, printed by each platform script when its staging is done.
# The two manual steps between here and a user seeing anything are the point of
# the draft: the maintainer installs what was staged, and only then publishes.
desktop_draft_summary() {
    local platform="$1"
    # The draft's own URL, from the API: a draft has no tag, so it is not the
    # `releases/tag/<tag>` address the announcement uses.
    local draft_url
    draft_url="$(gh release view "$DESKTOP_TAG" --repo "$RELEASE_REPOSITORY" --json url --jq .url)"

    echo ""
    echo "✓ staged $platform $SHORT_VERSION on the draft $DESKTOP_TAG"
    echo "  draft     $draft_url"
    echo "  commit    ${DESKTOP_SOURCE_COMMIT:0:7} (what publishing will tag)"
    echo ""
    echo "  Nothing is public yet. To test what was staged:"
    echo "    gh release download $DESKTOP_TAG --repo $RELEASE_REPOSITORY --dir ~/Downloads"
    echo ""
    echo "  When both platforms are staged and both have been tested, publish and announce:"
    echo "    gh release edit $DESKTOP_TAG --repo $RELEASE_REPOSITORY --draft=false"
    echo "    make desktop-announce"
}
