#!/usr/bin/env bash
# The desktop train's steps, run by `.github/workflows/desktop-train.yml`
# (the cut) and `.github/workflows/desktop-publish.yml` (the publish), both
# started by the maintainer — docs/architecture/release-automation-roadmap.md, Phases 5 and 6.
#
# Usage: desktop-train.sh plan           decide stop / cut / recut; for a cut, make
#                                        the release commit and push it to a
#                                        scratch branch
#        desktop-train.sh draft          start this version's draft afresh on the
#                                        checked-out commit
#        desktop-train.sh check-assets   fail unless every platform is on the draft
#        desktop-train.sh check-publish  decide stop / publish for the full
#                                        release's draft; fail unless it is
#                                        complete and on main
#
# `plan` holds no release secret: it runs `cargo update` (inside set-versions)
# and pushes only a scratch branch, with GITHUB_TOKEN. The App token that moves
# `main` lives in the workflow's `cut` job, behind the `release` environment's
# reviewer (roadmap D5).
#
# Environment: GH_TOKEN; plan and check-publish also read RELEASE_HOLD (the repository
# variable, D4); plan reads DRY_RUN and RESTAGE (true | false), GITHUB_RUN_ID / GITHUB_RUN_ATTEMPT,
# DISCORD_PR_WEBHOOK. Outputs go to $GITHUB_OUTPUT, notes for the person who
# approves the cut to $GITHUB_STEP_SUMMARY (stdout when run by hand).

set -euo pipefail

fail() {
    echo "error: $*" >&2
    exit 1
}

REPOSITORY_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

output() { echo "$1=$2" >> "${GITHUB_OUTPUT:-/dev/stdout}"; }
summary() { printf '%s\n' "$@" >> "${GITHUB_STEP_SUMMARY:-/dev/stdout}"; }

# shellcheck source=lib/discord.sh
source "$REPOSITORY_DIR/tools/release/lib/discord.sh"

# The repository-level webhook, no environment: an empty-month note needs no
# approval. Failures go to #ci-alerts through ci-alerts.yml.
notify() {
    [[ -n "${DISCORD_PR_WEBHOOK:-}" ]] || { echo "warning: DISCORD_PR_WEBHOOK is not set — not posting: $1" >&2; return 0; }
    discord_post "$DISCORD_PR_WEBHOOK" "$1" || fail "cannot post to Discord"
}

# The version this run cuts: the month it is in Taiwan.
train_version() { TZ=Asia/Taipei date +%Y.%-m.0; }

# The version check-publish publishes: the one unpublished full release, even
# when it was cut in an earlier month; this month's when there is none, which
# check_publish then reports. Never one older than what is published: the
# announcement would point the website and every installed copy back at it.
# Runs before the library is sourced, which fixes every name from the version.
publish_version() {
    local releases drafts newest
    releases="$(gh release list --repo taigikeyboard/taigikeyboard --limit 100 --json tagName,isDraft \
        --jq '.[] | select(.tagName | test("^desktop-[0-9]+\\.[0-9]+\\.[0-9]+$")) | "\(.isDraft) \(.tagName | ltrimstr("desktop-"))"')" ||
        fail "cannot list the releases"
    drafts="$(awk '$1 == "true" && $2 ~ /^[0-9][0-9][0-9][0-9]\.[0-9]+\.0$/ { print $2 }' <<< "$releases")"
    [[ -n "$drafts" ]] || { train_version; return; }
    [[ "$drafts" != *$'\n'* ]] ||
        fail "more than one unpublished full release: ${drafts//$'\n'/, } — delete the drafts that are superseded, then publish again"
    newest="$(awk '$1 == "false" { print $2 }' <<< "$releases" | sort -V | tail -1)"
    [[ -z "$newest" || "$(printf '%s\n' "$newest" "$drafts" | sort -V | tail -1)" == "$drafts" ]] ||
        fail "the draft desktop-$drafts is older than the published desktop-$newest — delete it"
    printf '%s\n' "$drafts"
}

# Whether this version's draft already carries every installer and receipt.
draft_is_complete() {
    local asset name
    _read_staged_asset_names || return 1
    for asset in "${DESKTOP_ASSETS[@]}"; do
        for name in "$asset" "$asset.sha256"; do
            grep -qxF "$name" <<< "$STAGED_ASSET_NAMES" || return 1
        done
    done
}

plan() {
    if [[ -n "${RELEASE_HOLD:-}" ]]; then
        summary "RELEASE_HOLD is set (\"$RELEASE_HOLD\") — no cut. \`gh variable delete RELEASE_HOLD\` resumes the train."
        output action stop
        return
    fi

    local version="$SHORT_VERSION" head
    head="$(git -C "$REPOSITORY_DIR" rev-parse HEAD)"
    output version "$version"
    # Stage (move main, draft, sign, beta) only on a real run from main.
    local stage=true
    [[ "${DRY_RUN:-false}" != true ]] || stage=false
    output stage "$stage"

    # The cut's release commit is already on main: re-stage the draft from
    # main's tip (a fix landed after the cut, or a failed run is retried).
    if python3 "$REPOSITORY_DIR/tools/release_notes.py" check-versions --train desktop --version "$version" > /dev/null 2>&1; then
        local state
        state="$(desktop_release_state)" || exit 1
        [[ "$state" != published ]] ||
            fail "$DESKTOP_TAG is already published — a fix now is a patch: make version-desktop ${version%.0}.1, then /release-desktop <platform>"
        # A second `/release train`, queued behind the first, must not delete what it staged.
        if [[ "${RESTAGE:-true}" != true && "$state" == draft ]] && draft_is_complete; then
            summary "The $DESKTOP_TAG draft is already complete — nothing to do. To replace it: \`/release train restage:True\`, or \`gh workflow run desktop-train.yml\`."
            output action stop
            return
        fi
        summary "The tree is already at $version: re-staging the $DESKTOP_TAG draft from ${head:0:7}."
        output action recut
        output source_sha "$head"
        return
    fi

    # Empty month: the generated notes — the whole release body (D2) — list no
    # pull request.
    local notes previous
    notes="$(mktemp)"
    previous="$(previous_desktop_tag)" || exit 1
    generated_release_notes "$head" "$previous" > "$notes"
    if ! grep -qE "/pull/[0-9]+" "$notes"; then
        local message="Desktop train: no pull request merged since $previous — no $version this month."
        summary "$message"
        output action stop
        if [[ "$stage" != true ]]; then
            echo "dry run — would post: $message"
        else
            notify "$message"
        fi
        return
    fi

    # The release commit. set-versions refuses a downgrade, so a mid-month
    # dispatch after a patch (tree YYYY.M.P) stops here.
    python3 "$REPOSITORY_DIR/tools/release_notes.py" set-versions --train desktop --version "$version"
    python3 "$REPOSITORY_DIR/tools/release_notes.py" check-versions --train desktop --version "$version"
    [[ -z "$(git -C "$REPOSITORY_DIR" ls-files --others --exclude-standard)" ]] ||
        fail "set-versions left untracked files — the release commit would not be what was built"
    git -C "$REPOSITORY_DIR" \
        -c user.name='github-actions[bot]' \
        -c user.email='41898282+github-actions[bot]@users.noreply.github.com' \
        commit --quiet --all --message "chore(release): desktop $version"
    local commit branch
    commit="$(git -C "$REPOSITORY_DIR" rev-parse HEAD)"

    # Hosted builds check the commit out by sha, so it has to be on the remote
    # before main moves (and without main moving, on a dry run). The `finish`
    # job deletes the branch.
    # The token goes through the repository config, not argv, and is removed
    # straight after the push.
    branch="desktop-train/${GITHUB_RUN_ID:-local}-${GITHUB_RUN_ATTEMPT:-1}"
    git -C "$REPOSITORY_DIR" config --local http.https://github.com/.extraheader \
        "AUTHORIZATION: basic $(printf 'x-access-token:%s' "$GH_TOKEN" | base64 | tr -d '\n')"
    git -C "$REPOSITORY_DIR" push --quiet origin "HEAD:refs/heads/$branch" || {
        git -C "$REPOSITORY_DIR" config --local --unset-all http.https://github.com/.extraheader
        fail "cannot push $branch"
    }
    git -C "$REPOSITORY_DIR" config --local --unset-all http.https://github.com/.extraheader
    output scratch_branch "$branch"
    output action cut
    output source_sha "$commit"

    summary "### Cut $version" "" \
        "Approving the \`cut\` job fast-forwards \`main\` from ${head:0:7} to this one commit:" \
        "https://github.com/$RELEASE_REPOSITORY/compare/$head...$commit" "" \
        "<details><summary>Release notes (generated)</summary>" "" "$(cat "$notes")" "" "</details>"
}

draft() {
    reset_desktop_draft
    local release_id
    release_id="$(gh release view "$DESKTOP_TAG" --repo "$RELEASE_REPOSITORY" --json databaseId --jq .databaseId)"
    [[ -n "$release_id" ]] || fail "cannot read the draft $DESKTOP_TAG's id back"
    output release_id "$release_id"
    # An earlier month's draft — held, never published — is not removed here;
    # it is the maintainer's to delete.
    local stale
    stale="$(other_desktop_drafts)"
    [[ -z "$stale" ]] || summary "Older unpublished desktop drafts: $stale — delete them once this one supersedes them."
}

# What `publish` re-reads before publishing, from the REST release object:
# "<tag> <target> <draft> <asset ids>". A re-uploaded asset gets a new id, so a
# build re-attached while the approval waited is not published unchecked. The
# same expression is in desktop-publish.yml (its job has no checkout).
RELEASE_FINGERPRINT_JQ='"\(.tag_name) \(.target_commitish) \(.draft) \([.assets[].id] | sort | map(tostring) | join(","))"'

stop_publish() {
    summary "$1"
    output action stop
    exit 0
}

# Every unpublished desktop draft other than DESKTOP_TAG, space-separated.
other_desktop_drafts() {
    gh release list --repo "$RELEASE_REPOSITORY" --limit 100 --json tagName,isDraft \
        --jq "[.[] | select(.isDraft and (.tagName | startswith(\"desktop-\")) and .tagName != \"$DESKTOP_TAG\") | .tagName] | join(\" \")"
}

check_assets() {
    require_staged_assets macos windows linux chromeos extension
}

# Publish the draft only when it is complete and staged from a commit main has.
# Holds no secret; the workflow's `publish` job re-reads the draft and publishes
# it with the App token after the approval.
check_publish() {
    output version "$SHORT_VERSION"
    [[ -z "${RELEASE_HOLD:-}" ]] ||
        stop_publish "RELEASE_HOLD is set (\"$RELEASE_HOLD\") — not publishing. \`gh variable delete RELEASE_HOLD\`, then \`gh workflow run desktop-publish.yml\`."

    local state others release_id url fingerprint tag target status tagged
    state="$(desktop_release_state)" || exit 1
    case "$state" in
        absent)
            # An empty month (posted by `plan`) or a failed cut (posted by ci-alerts.yml).
            others="$(other_desktop_drafts)"
            [[ -z "$others" ]] || summary "Other unpublished desktop drafts: $others — a patch is published by hand."
            stop_publish "No $DESKTOP_TAG draft — nothing to publish (an empty month, or the cut did not stage)."
            ;;
        published) stop_publish "$DESKTOP_TAG is already published." ;;
    esac

    # The asset names embed the version, and each build only joins a draft
    # targeting the commit it built, so a complete set proves the draft was
    # built from a tree at $SHORT_VERSION.
    require_staged_assets macos windows linux chromeos extension

    read -r release_id url < <(gh release view "$DESKTOP_TAG" --repo "$RELEASE_REPOSITORY" \
        --json databaseId,url --jq '"\(.databaseId) \(.url)"') ||
        fail "cannot read the draft $DESKTOP_TAG"
    fingerprint="$(gh api "repos/$RELEASE_REPOSITORY/releases/$release_id" --jq "$RELEASE_FINGERPRINT_JQ")" ||
        fail "cannot read the draft $DESKTOP_TAG"
    read -r tag target _ <<< "$fingerprint"
    [[ "$target" =~ ^[0-9a-f]{40}$ ]] ||
        fail "the $DESKTOP_TAG draft targets '$target', not a commit — the tag would name whatever that is on publish; re-stage with gh workflow run desktop-train.yml"
    # The commit the cut (or a re-stage) staged is on main; main may have moved
    # on since.
    status="$(gh api "repos/$RELEASE_REPOSITORY/compare/main...$target" --jq .status)" ||
        fail "cannot compare ${target:0:7} with main"
    case "$status" in
        identical | behind) ;;
        *) fail "the $DESKTOP_TAG draft targets ${target:0:7}, which is not on main (compare: $status) — only a reviewed commit is published" ;;
    esac
    # Publishing reuses an existing tag and ignores the target; published
    # releases are immutable, so a stray tag must stop it here.
    tagged="$(desktop_tag_commit)"
    [[ -z "$tagged" || "$tagged" == "$target" ]] ||
        fail "the tag $tag names ${tagged:0:7}, not the draft's ${target:0:7} — publishing would ship the tag's commit; re-stage with gh workflow run desktop-train.yml"

    output action publish
    output release_id "$release_id"
    output fingerprint "$fingerprint"
    summary "### Publish $SHORT_VERSION" "" \
        "Approving the \`publish\` job publishes the $DESKTOP_TAG draft on ${target:0:7} (every installer staged): $url" "" \
        "Publishing fires desktop-announce.yml, which asks for its own approval. Check \`RELEASE_HOLD\` is still unset before approving."
}

# The release object's names: `plan` names this month's version and
# `check-publish` the draft's (a mid-month patch moves the tree past both); the other
# steps read the version from the checkout (the release commit).
SHORT_VERSION=""
case "${1:-}" in
    plan) SHORT_VERSION="$(train_version)" ;;
    # Held, nothing is published, so the drafts are not looked at.
    check-publish)
        if [[ -n "${RELEASE_HOLD:-}" ]]; then SHORT_VERSION="$(train_version)"; else SHORT_VERSION="$(publish_version)"; fi
        ;;
esac
# shellcheck source=lib/desktop-release.sh
source "$REPOSITORY_DIR/tools/release/lib/desktop-release.sh"

case "${1:-}:$#" in
    plan:1) plan ;;
    draft:1) draft ;;
    check-assets:1) check_assets ;;
    check-publish:1) check_publish ;;
    *)
        echo "usage: desktop-train.sh plan | draft | check-assets | check-publish" >&2
        exit 2
        ;;
esac
