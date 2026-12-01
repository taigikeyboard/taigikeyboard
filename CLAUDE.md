@AGENTS.md
@docs/contributing/known-pitfalls.md

# Claude Code

Everything above is shared with every agent. This section is Claude Code–specific.

- **Path-scoped rules** — `.claude/rules/*.md` are pointers: each carries a `paths:` glob and names the `docs/contributing/` guide to read, once per session, when a matching file is first touched. Rule content lives only in `docs/contributing/`; the globs mirror `docs/contributing/README.md` § Which guide for which path (`make lint-agent-rule-paths`).
- **Enforcement** (`.claude/settings.json`) — `.claude/hooks/block-project-config.sh` plus `permissions.deny` block edits to `.xcodeproj` / `.pbxproj` / `.xcworkspace` (Core Principle #1) at edit time — for other tools, CI's `xcode-project.yml` fails a pull request from a non–code-owner that touches them; a `PreToolUse` hook scans the `gh pr create` command for personal identifiers and runs `make lint`, blocking the PR when either fails.
- **Skills** (`.claude/skills/`) — `audit`, `deps`, `upgrade-check` (read-only reports); `dogfood` (manual test sentences from `corpus/`); `e2e` (end-to-end typing run); `layout` (layout test: corpus typing on every platform — web page, Android emulator, iOS simulator, Windows box, Linux VMs, browser extension, macOS when named — with layout checks and screenshots); `soak` (install a desktop build — staged beta, a version, or main's nightly — on the desktop targets and type randomly drawn corpus clauses like a person for 30 minutes each, with CPU / memory / log monitoring); `previews` (regenerate the mobile Theme / Layout card screenshots from the real keyboard view); `release-desktop` (one desktop platform's hotfix patch — the monthly desktop release is the automatic train, `docs/architecture/desktop-release.md`); it stops before publishing — run only on the maintainer's instruction. A mobile release is `make release-mobile`, no skill.
- **Agents** (`.claude/agents/`) — `Explore` (Haiku override of the built-in search agent), `log-reader` (Haiku: build / test log → per-target failures), `phonetics-specialist` (cited TL/POJ/TPS answers), `refactor-reviewer` (behaviour-freeze review of a refactor diff).
- **LSP** — rust-analyzer / swift / kotlin plugins: prefer go-to-definition / references over grep + Read chains.
- **Maintainer-private instructions** — a gitignored `CLAUDE.local.md` at the repository root, when present.
