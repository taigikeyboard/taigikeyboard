# Desktop release — one draft, every desktop build, published by hand

How a desktop version (macOS + Windows + Linux + ChromeOS + the browser extension, one shared number) gets from a commit to
a user. The platform-specific halves are `macos-release.md` (certificates,
notarization, the package), `windows-release.md` (signing status, the
installer, the box), `linux-release.md` (the `.deb` / `.rpm` / Arch packages)
`chromeos-release.md` (the Chrome Web Store zip) and `browser-extension.md`
§ Release (the extension's store zip); everything below is shared by all, and is the single
description of the flow — the platform documents link here rather than repeat it.
Nightly test builds of `main` are outside this flow: `nightly-builds.md`.

## The flow

A desktop release happens in two halves with a beta window between them, and
**nothing reaches a user until the draft is published** — when the maintainer
starts the publish and approves its job — apart from the beta links posted to
the Discord channel of `DISCORD_BETA_WEBHOOK` (#announcements), which the stage sends on its own:

| | Runs | Does |
|---|---|---|
| Cut | `/release train` in Discord (§ One-time: the Discord trigger), or `gh workflow run desktop-train.yml` (`-f dry_run=true` plans and builds only) — `.github/workflows/desktop-train.yml` | Stops while `RELEASE_HOLD` is set, when `/release train` finds this month's draft already complete (`/release train restage:True` replaces it, and `gh workflow run` always does), or with a Discord note when no pull request merged since the last desktop release. Otherwise writes the `YYYY.M.0` release commit, then three `release`-environment approvals: **cut** fast-forwards `main` to it with the App token; **sign the installer** signs the Windows half once it is built (`windows-release.md` § Signing); after every platform built and attached, **sign-and-beta** signs and notarizes the `.pkg`, checks the draft carries every installer and mirrors it to R2 and posts it to Discord (Beta row). A re-run in a month whose release commit is already on `main` re-stages the draft from `main` (the two signing approvals). The start and any failure post to #ci-alerts |
| Stage all | `make desktop-release` (any machine with `gh`) — what the train's builds replace; kept for a re-stage by hand | Creates the empty draft on this commit, then dispatches `macos-build.yml`, `windows-build.yml`, `linux-build.yml`, `chromeos-build.yml` and `extension-build.yml` together and waits for each: GitHub-hosted runners build the signed, notarized `.pkg`, the `.exe`, the Linux `.deb` / `.rpm` / Arch packages and the two Chrome Web Store zips (ChromeOS, browser extension) from the same commit and attach them to the same draft. Every platform or none, onto a draft it re-creates each run (`tools/release/stage-desktop.sh`) |
| Stage a patch | `make desktop-patch PLATFORM=macos\|windows\|linux\|chromeos\|extension` | The same run for ONE platform: its installers only, on a draft of their own version. Windows and macOS wait for the signing approval |
| Beta | **automatic** dispatch of `desktop-beta.yml` at the end of a successful stage; the run waits for the maintainer's approval like every job using the `release` environment (required reviewer since 2026-11-14; only `main` and ruleset-protected `*-*.*.*` tags may use its secrets) | Copies the draft's installers to R2 `beta/<version>-<sha7>-<run id>/` for testers, who cannot open a draft, and lists the links in the run's job summary. Only the newest beta is kept (`tools/release/beta-release.sh`). The run then posts each installer's R2 link to the Discord channel of `DISCORD_BETA_WEBHOOK` (#announcements), with link previews suppressed, through the `DISCORD_BETA_WEBHOOK` secret (`release` environment); a failed post only warns — the job summary still has the links. The beta is not on the website (2026-11-14) |
| **Test** | the maintainer and the beta testers, optional, between the cut and the publish | Open the draft's page — a draft is visible in the web UI to anyone who can write the repository — download the assets, install, use them |
| Publish | `/release publish` in Discord, or `gh workflow run desktop-publish.yml` — `.github/workflows/desktop-publish.yml`; a patch is still published by hand (**Publish release** on the draft's page, or `gh release edit desktop-<version> --draft=false`) | Takes the one unpublished `desktop-YYYY.M.0` draft, whichever month cut it. Stops while `RELEASE_HOLD` is set or when there is no such draft. Fails (#ci-alerts) when there is more than one or the draft is older than the newest published version, and unless the draft carries every installer and `.sha256`, targets a commit `main` has, and no tag names another commit. Then one `release`-environment approval: **publish** publishes the draft with the App token, which creates the tag. To stop it, reject that approval (a failure note in #ci-alerts) |
| Announce | **automatic** — publishing fires `.github/workflows/desktop-announce.yml` | Proves each download is anonymously reachable, writes every `_data/*_release.json` in one commit, waits for the live macOS and Windows appcasts (Linux, ChromeOS and the browser extension have none). A release carrying a macOS `.pkg` then bumps the Homebrew cask (next row). Once the website is live, the release is posted to #announcements (`DISCORD_BETA_WEBHOOK`): the version, one bullet per platform, the website's download link — last in the job, even after a cask or store failure, and only on the first attempt of the run publishing fired, so a re-run never posts it twice; a dispatch with `post_announcement` posts it when that run never did. A successful run posts nothing else; a failed one (a refused post included) posts to #ci-alerts. `make desktop-announce` is the same script, for a re-run; it prints the #announcements text without posting it |
| Submit to the Chrome Web Store | **automatic** — `desktop-announce.yml`, after the cask, for each Chrome Web Store zip the release carries; after a local `make desktop-announce`, the `chrome-web-store.sh submit` commands it printed | Uploads `TaigiKeyboard-<version>-chromeos.zip` and `TaigiKeyboard-<version>-extension.zip`, each to its own item, and submits each for review — the package only, never the listing. The store, not the release, is how users install and update it. Steps and failure cases: `chromeos-release.md` § Upload; the extension step runs even when the ChromeOS one is refused |
| Bump the Homebrew cask | **automatic** — `desktop-announce.yml`, once the whole announcement succeeded; after a local `make desktop-announce`, `bash tools/release/bump-cask.sh <macos_version> <macos_sha256>` with the values it printed | `tools/release/bump-cask.sh` sets `version` and `sha256` (the announcement's hash of the package, checked against its receipt and the R2 copy) in `Casks/taigikeyboard.rb` of `taigikeyboard/homebrew-tap`; idempotent, refuses a downgrade. Then a job without secrets runs `brew trust --cask taigikeyboard/tap/taigikeyboard` (current Homebrew loads a non-official cask only once trusted) and `brew audit --cask --strict --online taigikeyboard/tap/taigikeyboard` — after the push (rationale: `release-automation-roadmap.md` Phase 7), so an audit failure (#ci-alerts) means the live cask is wrong: fix or revert the tap commit by hand. A failed announcement leaves the cask alone; re-running it bumps the cask. A Windows-, Linux-, ChromeOS- or extension-only patch leaves the cask alone |

### Hold, hotfix, re-stage

| Situation | What the maintainer does | Effect |
|---|---|---|
| Something is wrong with this month's build | `gh variable set RELEASE_HOLD --body "<reason>"` | `/release train` and `/release publish` do nothing while it is set |
| Resume | `gh variable delete RELEASE_HOLD`, fix on `main`, then `/release train restage:True` | A month whose release commit is already on `main` re-stages the draft from `main`'s tip (no version commit, only the two signing approvals). Then `/release publish`. A later month's cut leaves an unpublished older draft in place, and the publish refuses to choose between two: delete the superseded one |
| A fix while the draft is staged | Fix on `main`, then `/release train restage:True` | Re-stages the same `YYYY.M.0` draft from `main`'s tip; no patch, since the release is not out yet. Only within the draft's own month: later, `/release train` cuts the new month's version, and the old draft has to be deleted |
| A published release needs a fix (hotfix) | Fix on `main`, `make version-desktop YYYY.M.P`, `/release-desktop <platform>` (`make desktop-patch PLATFORM=<platform>`), test, publish by hand | One platform's patch on its own draft; `/release publish` never publishes a patch, and the next cut lines every platform up again |

Between releases the tree carries the last **published** version; only the
cut's release commit moves it to `YYYY.M.0` (maintainer, 2026-11-13). No
pre-bump: a hold or an empty month would leave a wrong month in the tree, and a
mid-month hotfix `YYYY.M.P` stays above the tree's number.

### Version numbers: full releases and patches

The desktop train is numbered by the calendar, `YYYY.M.P`, from the first
release after 3.9.0, the last SemVer one. Every CalVer number is higher
than it (macOS build version 20261200 > 30900). A **full release** is the
month's `YYYY.M.0` and stages every platform: 2026.12.0, 2027.1.0. A **patch**
bumps the third number within its month and stages only the platform it fixes:
2026.12.1 macOS, 2026.12.2 Windows — and a patch before the first train is
2026.11.P. Month and patch carry no leading zero (Cargo's SemVer parser refuses
one); `set-versions` refuses anything else for this train. The patch counter is
shared, so each patch is one version, one tag, one draft; a platform skips the
numbers it did not ship (Windows goes 2026.12.0 → 2026.12.2) and its update check
only compares, so the gap is harmless. Announcing a patch writes only its
platform's `_data` / appcast, so the
others keep offering the version they have. The next full release lines every
platform up again. Setting the number, and why minor and patch each stop
at 99: [`manual-release-notes.md` § Set the version](manual-release-notes.md#set-the-version).

Staging creates no tag — publishing does — and a draft has no public asset URL,
so no user, no search engine and no installed copy can reach the draft itself.
The beta's R2 copy is public to anyone holding its URL (posted only to the
Discord channel of `DISCORD_BETA_WEBHOOK`), never named by an appcast, a download button or the cask.
`make desktop-release` / `make desktop-patch` delete an existing draft for the
version first and rebuild everything on it from one commit
(`tools/release/stage-desktop.sh`); a version that has already been
**published** stops the run.

Beside each installer goes a `.sha256` of what was staged. It is what a
user can check a manual download against, and it is what `windows-release.md`
and `linux-release.md` promise every release publishes.

The release goes in **this** repository; only the website's own data goes to
`taigikeyboard/taigikeyboard.github.io`:

| What | Where | Why there |
|---|---|---|
| Each installer and its `.sha256` | assets on the GitHub release `desktop-<version>` **in this repository**, every desktop platform on one release | One desktop version is one release, beside the source it was built from: the tag names that commit, the notes list the pull requests merged up to it. Release assets live outside git, so they cost the repository no size or bandwidth allowance. |
| The download mirror: each installer and its `.sha256` | the Cloudflare R2 bucket `taigikeyboard-downloads`, served at `https://dl.taigikeyboard.tw/desktop/<asset>` — copied there by the announcement | GitHub's release-asset host crawls on some Taiwanese ISPs (HiNet measured ~40 KB/s on 2026-10-09, against ~16 MB/s from R2), so the website buttons and both appcasts name the mirror; the GitHub release stays the original it is checked against. See *One-time: the R2 mirror* and *Pruning the mirror*. |
| The beta copy of a draft | R2 `beta/<version>-<sha7>-<run id>/` (newest only), written by `desktop-beta.yml` | Internal testers have no write access to see a draft. A fresh prefix per run because the download host caches for 30 days and a re-stage at one commit builds different bytes. |
| `_data/{macos,windows,linux,linux_arm64,linux_rpm,linux_rpm_arm64,linux_arch,chromeos,extension}_release.json` | committed site data in the website repository — written only by the announcement, all in one commit (`tools/release/lib/release-site.sh`) | The landing page's download buttons read them (the ChromeOS and browser extension rows link to the store, which distributes the zip, and show the file's version); the macOS one links straight at the package, so its URL carries the version. Keeping it as data the release flow writes is what stops the page hard-coding a version, and what keeps the button off `/releases/latest` — that alias is repository-wide, and this repository's last release may be a Windows installer. |
| `appcast/{macos,windows}.json` | **rendered** from that data by the site's own build, served from `https://taigikeyboard.tw/appcast/` | Every installed copy has its URL baked in (`UpdateChecker.publishedURL`, `manifest::PUBLISHED_URL`) and expects a fixed shape, so the manifest stays a static file on the project's own domain rather than anything GitHub serves. Rendered rather than written, so each release is one committed file per platform: [`macos/updates/README.md` § One published fact, one committed file](../../macos/updates/README.md#one-published-fact-one-committed-file). |
| `Casks/taigikeyboard.rb` | the `taigikeyboard/homebrew-tap` repository (`brew install --cask taigikeyboard/tap/taigikeyboard`) | Homebrew finds a tap only in a repository named `homebrew-*`. The cask names the last **published** macOS `.pkg` — never a draft or the in-tree version — and its `livecheck` counts only published releases carrying a `TaigiKeyboard-<version>.pkg` asset, so a Linux-only patch release or a `mobile-*` tag never looks like a new macOS version. Its `url` is the R2 mirror (`https://dl.taigikeyboard.tw/desktop/`), so the bump follows the announcement that mirrors the package (`desktop-announce.yml`); `livecheck` names the GitHub repository explicitly. The app's own update check still applies (`auto_updates true`). |

Each platform's `publish-release.sh` owns only what that OS can assert about its
own artifact; everything above it is shared (see *Where it all lives* below).

### What staging checks, in order

1. The shared preconditions, before any evidence is gathered about the artifact,
   so a mistake costs a second rather than a notarization wait or a signtool
   round trip: `gh` present and authenticated, a dotted-integer version, a clean
   tree, and HEAD an ancestor of `origin/main` — not `main`'s tip, which may move
   between the platforms' staging runs and would strand whichever runs second.
   Then the release body: GitHub's generated notes for the pull requests merged
   between the previous published `desktop-*` release and HEAD (named
   explicitly, since the repository's latest release may be a `mobile-*` one),
   plus the Code signing policy link SignPath asks for
   (`tools/release/lib/desktop-release.sh` `_write_release_notes`).
2. What only that platform can assert about its own artifact: notarization,
   Gatekeeper and the package's declared identity on macOS
   (`macos-release.md`); the installer's name, VERSIONINFO and Authenticode
   state on Windows (`windows-release.md`). Both exist because the path argument
   can point at any file, while the tag and the manifest version come from the
   checkout — a stale artifact would otherwise be staged under the current
   version's name.
3. Whatever already exists for this version is pointed at this commit. Under
   `make desktop-release` the draft was just deleted, so this only matters when a
   platform's `publish-release.sh` is run directly: a draft's `targetCommitish`
   is rewritten to this exact SHA (never a branch name, which would tag whatever
   that branch points at on publish day), and a tag left by a hand-push or an
   earlier attempt is force-moved through the git refs API, since
   `gh release create` ignores `--target` once a tag exists. A release that is
   already **published** is refused rather than moved: its installers are
   downloadable, so moving its tag would rewrite what a version people already
   have means. Immutable releases (repository setting, on since 2026-11-04) lock
   its tag and assets too, so the only way forward is a new version.
4. `gh release create --draft --target <commit>` with that body as the notes,
   or an upload into the existing draft.
   Never `--clobber`, and never over an asset already staged: an identical one
   is verified in place, a differing one stops the run.
5. The staged asset is downloaded back — authenticated, since a draft has no
   anonymous URL — and its SHA-256 compared to the local file's, so what the
   maintainer is about to test is provably what was built.

### What announcing checks, in order

1. The release is published, not a draft. A manifest naming a draft points every
   installed copy at a download that does not exist.
2. For each platform's installer on it: the asset is fetched **with no
   credentials at all** — `curl -q --netrc-file /dev/null` is what guarantees
   that; an authenticated check cannot tell a public URL from a private one,
   which is how the first version of this shipped pointing at a private
   repository — and hashed, and its staged `.sha256` receipt is held to that
   hash. Both are then copied to the R2 mirror and the installer is read back
   from `https://dl.taigikeyboard.tw/desktop/<asset>`, again anonymously, and
   must hash the same. That mirror URL is what the site data and appcasts name,
   and the hash is what the Windows manifest and the Linux site data publish, so
   the digest each names is one the mirror was observed serving.
3. Every platform's data file is written to the website in **one** commit, so
   they cannot race each other's Pages deployment.
4. Each live appcast (macOS, Windows) is polled until it serves this version **and** its package
   URL (and on Windows the digest). Both fields, not just the version, because a
   render that dropped `packageURL` still reads as a valid update and would
   quietly cost every install the in-app download. The poll is also the only
   thing that proves the site built what was committed, since the manifest is
   rendered rather than written.

Step 2 gates step 3 on purpose. The manifest is what every installed copy polls,
so announcing a version before its download is reachable points all of them at
a 404 — and the developer's own browser, being logged in, cannot see it happen.

A platform whose installer is not on the release is skipped with a note, and its
manifest is left where it was: one platform can lag, and announcing the one that
is ready beats making it wait.

`macos/updates/README.md` and `windows/updates/README.md` document the manifest
wire formats.

### One-time: the announcement's token

The announcement commits to the website repository, which a workflow's own
`GITHUB_TOKEN` cannot reach. One fine-grained personal access token covers it:

- Repository access: `taigikeyboard/taigikeyboard` and
  `taigikeyboard/taigikeyboard.github.io`.
- Permissions: **Contents: read** on the first (the script reads the release),
  **Contents: write** on the second (it writes `_data/*_release.json`).
- Stored as the `SITE_CONTENTS_TOKEN` secret on `taigikeyboard/taigikeyboard`.

Give it an expiry and let it lapse: the day it does, the workflow fails loudly
and `make desktop-announce` from a machine with `gh` logged in does the same
job, so a release is never blocked on it.

### One-time: the failure channel

`.github/workflows/ci-alerts.yml` posts every failed release, publish or
deploy run (the train, publish, announce, beta, nightly, Web,
Layout store deploy, the release identity check and hand-dispatched platform
builds) to the Discord channel
#ci-alerts. Its webhook URL is the repository-level secret
`DISCORD_CI_ALERTS_WEBHOOK` — not an environment secret, so a failure is
reported without waiting for an approval. Without it the workflow warns and
posts nothing. It also posts when a Desktop train run starts (held,
empty-month and dry runs included, since the post precedes
the plan), so the cut's `release` approvals are not
missed. A rejected `release` approval is expected to conclude `failure`
and alert (not yet observed).

### One-time: the release App

The train acts through a GitHub App, not `GITHUB_TOKEN`
(`release-automation-roadmap.md` D3). This section is the one
place its setup is written down.

- App `taigikeyboard-app`, owned by the `taigikeyboard` organization, installed
  on `taigikeyboard/taigikeyboard` and `taigikeyboard/homebrew-tap`.
- Permissions: **Contents**, **Actions**, **Issues** and **Pull requests**:
  write. **Workflows** is deliberately absent and must stay so: GitHub refuses
  a push by an App without it that adds or changes a file under
  `.github/workflows/`. The `release` environment's branch gate (only `main` and
  `*-*.*.*` tags, both of which the App may bypass) relies on that refusal,
  alongside the environment's required reviewer, to
  keep a leaked token from running a rewritten workflow with the `release`
  secrets. The release commit only touches version files.
- Bypass mode **Always** on the `main` ruleset (release commit) and the
  `release tags` ruleset (publishing creates the `desktop-*` tag).
  `homebrew-tap` has no ruleset; the announcement commits the cask bump there
  with a token limited to its contents.
- Stored in the `release` environment: variable `RELEASE_APP_CLIENT_ID` (the
  client id, not the deprecated numeric app id) and secret `RELEASE_APP_PRIVATE_KEY` (the
  `.pem`).
- The train's release commit is written without it: the `plan` job (no
  secret) commits as `github-actions[bot]` and pushes a scratch branch with
  `GITHUB_TOKEN`; the `cut` job checks out nothing and uses the App token only
  to fast-forward `main` to that commit, after checking it is one commit on
  top of `main` touching only version and lock files. Commits the App makes
  itself carry `taigikeyboard-app[bot]`,
  `356315920+taigikeyboard-app[bot]@users.noreply.github.com`.

Rotating the key: new private key on the App's settings page → replace
`RELEASE_APP_PRIVATE_KEY` → delete the old key → `gh workflow run
release-identity.yml`, which mints a token with every permission above for both
repositories and checks both bypasses. It changes nothing; run it after any
change to the installation too.


### One-time: the Discord trigger

`/release train` and `/release publish` go to the Cloudflare Worker `desktop-release-trigger`
(`tools/release/discord-trigger/`). It accepts a command only with Discord's
signature, from one channel and one user, and starts the workflow on `main`;
the reply links the run. It approves nothing: every signing, cut and publish job
still waits for the `release` environment's reviewer on GitHub.

1. Discord Developer Portal: create an application of its own — a server
   reaches an application's commands either through this Worker or through a
   connected bot, never both — and install it to the server with the scope
   `applications.commands`. Keep its public key and its bot token.
2. GitHub: a fine-grained personal access token with resource owner
   `taigikeyboard`, for the repository `taigikeyboard/taigikeyboard` only, permission **Actions: write** and nothing else. Never add
   **Deployments**: with it the token could approve the `release` jobs.
3. In `tools/release/discord-trigger/`, deploy and set the four secrets. The
   ids come from Discord's Copy ID (Settings → Advanced → Developer Mode) and
   stay out of the repository:

   ```bash
   npx wrangler@4 deploy
   npx wrangler@4 secret put DISCORD_PUBLIC_KEY
   npx wrangler@4 secret put ALLOWED_CHANNEL_ID
   npx wrangler@4 secret put ALLOWED_USER_ID
   npx wrangler@4 secret put GITHUB_TOKEN
   ```

4. Developer Portal → General Information → **Interactions Endpoint URL**: the
   `workers.dev` URL the deploy printed. Discord saves it only once the Worker
   answers its signed ping.
5. `DISCORD_BOT_TOKEN=… node register-commands.mjs <server id>` creates the
   command; run it again after changing it.

When the GitHub token expires, the reply says `HTTP 401`: make a new one and
repeat its `secret put`. A leaked token can start, cancel and disable workflows —
a nightly or a web deploy of `main` included, which no reviewer gates — and
delete a draft by starting the train, but cannot sign or publish a desktop
release; revoke it on GitHub.

### One-time: the R2 mirror

The announcement uploads to the R2 bucket `taigikeyboard-downloads` through R2's
S3-compatible API with the AWS CLI (preinstalled on `ubuntu-latest`; `brew
install awscli` for a local run):

- In the Cloudflare dashboard, R2 → Manage API tokens → **Account API token**,
  permission **Object Read & Write**, bucket `taigikeyboard-downloads` only.
- Stored as three secrets on `taigikeyboard/taigikeyboard`: `R2_ACCESS_KEY_ID`,
  `R2_SECRET_ACCESS_KEY`, `R2_ACCOUNT_ID` (the id in the S3 endpoint
  `https://<id>.r2.cloudflarestorage.com`). A local `make desktop-announce`
  exports the same three.
- The bucket uses the **Standard** storage class — Infrequent Access is outside
  the free tier — and its custom domain is `dl.taigikeyboard.tw`; the `r2.dev`
  URL stays disabled.

### Pruning the mirror

The announcement only adds to `desktop/`. (The beta run deletes older `beta/`
prefixes itself; it never touches `desktop/`.) Removing a superseded version is a
manual step, after its successor is announced on every platform: a manifest an
installed copy has already fetched, or a cached download page, can still name
the old object, so deleting it at announce time would turn those into failed
downloads. List what every `_data/*_release.json` file names, and delete
every other `desktop/` object (and its `.sha256`) with `aws s3 rm` against the
same endpoint. GitHub keeps every release, so older versions stay downloadable
there.

## Where it all lives

| Piece | File |
|---|---|
| The release object: preflight, draft, tag alignment, create-or-attach, read-back | `tools/release/lib/desktop-release.sh` |
| The Discord commands that start the cut and the publish | `tools/release/discord-trigger/` |
| The website: anonymous fetches, the R2 mirror (`require_r2`, `r2`), the one-commit site write, the manifest poll | `tools/release/lib/release-site.sh` |
| The announcement, run by the publish | `tools/release/announce-release.sh` + `.github/workflows/desktop-announce.yml` |
| What only a Mac can say about the package | `macos/scripts/publish-release.sh` |
| What only Windows can say about the installer | `windows/scripts/publish-release.sh` |
| The Linux package and its attach step | `linux/Makefile` (`deb` / `rpm` / `arch`), `.github/workflows/linux-build.yml`, `linux-release.md` |
| The manifest wire formats | `macos/updates/README.md`, `windows/updates/README.md` |
