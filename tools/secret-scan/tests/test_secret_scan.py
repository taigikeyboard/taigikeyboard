"""Unit and integration tests for tools/secret-scan and .claude/hooks/lint-before-pr.sh."""

from __future__ import annotations

import json
import os
import shutil
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
SECRET_SCAN_DIR = ROOT / "tools" / "secret-scan"
PRIVATE_SCAN = SECRET_SCAN_DIR / "private-denylist-scan.sh"
GITLEAKS_SCAN = SECRET_SCAN_DIR / "gitleaks-scan.sh"
SCAN_BRANCH = SECRET_SCAN_DIR / "scan-branch.sh"
LINT_BEFORE_PR = ROOT / ".claude" / "hooks" / "lint-before-pr.sh"
MISE_PREFIX_SCRIPT = ROOT / "tools" / "mise-path-prefix.sh"

SYNTHETIC_MARKER = "SYNTHETIC_DENYLIST_MARKER_1148"
SYNTHETIC_EMAIL = "alice@secretdomain.test"
SYNTHETIC_EMAIL_2 = "bob@secretdomain.test"

GITLEAKS_TEST_CONFIG = """[extend]
useDefault = true

[[rules]]
id = "synthetic-email"
description = "Synthetic test email rule"
regex = '''[A-Za-z0-9._%+-]+@secretdomain\\.test'''
keywords = ["@"]
"""


def _mise_path() -> str:
    prefix = ""
    if MISE_PREFIX_SCRIPT.is_file():
        prefix = subprocess.run(
            ["sh", str(MISE_PREFIX_SCRIPT)],
            check=False,
            capture_output=True,
            text=True,
        ).stdout
    return prefix + os.environ.get("PATH", "")


TEST_PATH = _mise_path()
GITLEAKS_BIN = shutil.which("gitleaks", path=TEST_PATH)
GITLEAKS_VERSION = (
    subprocess.run(
        [GITLEAKS_BIN, "version"],
        check=True,
        capture_output=True,
        text=True,
    ).stdout.strip()
    if GITLEAKS_BIN
    else None
)
JJ_BIN = shutil.which("jj")
JQ_BIN = shutil.which("jq")


class SecretScanTestBase(unittest.TestCase):
    """Shared temp-repo helpers for Git, Jujutsu, gitleaks, and hook tests."""

    def temp_dir(self) -> Path:
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        return Path(holder.name)

    def base_env(
        self,
        *,
        denylist: Path | None = None,
        jj_config: Path | None = None,
        extra: dict[str, str] | None = None,
    ) -> dict[str, str]:
        env = dict(os.environ)
        env["PATH"] = TEST_PATH
        if denylist is None:
            env["TAIGI_PRIVATE_DENYLIST"] = str(self.temp_dir() / "missing-denylist.txt")
        else:
            env["TAIGI_PRIVATE_DENYLIST"] = str(denylist)
        if jj_config is not None:
            env["JJ_CONFIG"] = str(jj_config)
        if extra:
            env.update(extra)
        return env

    def write_denylist(self, lines: list[str] | None = None) -> Path:
        path = self.temp_dir() / "private-denylist.txt"
        body = (
            "\n".join(lines) + "\n"
            if lines is not None
            else f"# synthetic test entries\n{SYNTHETIC_MARKER}\n"
        )
        path.write_text(body, encoding="utf-8")
        return path

    def write_jj_config(self, toml_text: str = "") -> Path:
        cfg = self.temp_dir() / "jj-config.toml"
        cfg.write_text(
            '[user]\nname = "Test"\nemail = "test@example.com"\n' + toml_text,
            encoding="utf-8",
        )
        return cfg

    def write_gitleaks_files(
        self, repo: Path, baseline_commit: str, *, version: str | None = None
    ) -> None:
        (repo / ".gitleaks.toml").write_text(GITLEAKS_TEST_CONFIG, encoding="utf-8")
        ver = version if version is not None else (GITLEAKS_VERSION or "8.30.1")
        (repo / ".gitleaks-scanned").write_text(
            f"commit={baseline_commit}\ndate=2026-11-14\ngitleaks={ver}\n",
            encoding="utf-8",
        )

    def git(self, repo: Path, *args: str) -> str:
        return subprocess.run(
            [
                "git",
                "-C",
                str(repo),
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.com",
                "-c",
                "commit.gpgsign=false",
                *args,
            ],
            check=True,
            capture_output=True,
            text=True,
        ).stdout.strip()

    def jj(self, repo: Path, env: dict[str, str], *args: str) -> str:
        return subprocess.run(
            ["jj", "--no-pager", "--color=never", "--quiet", "-R", str(repo), *args],
            check=True,
            capture_output=True,
            text=True,
            env=env,
        ).stdout.strip()

    def init_git_repo(self, repo: Path) -> str:
        repo.mkdir(parents=True, exist_ok=True)
        self.git(repo, "init", "-q", "-b", "main")
        (repo / ".gitignore").write_text("*.ignored\n", encoding="utf-8")
        (repo / "tracked.txt").write_text("initial\n", encoding="utf-8")
        self.git(repo, "add", ".gitignore", "tracked.txt")
        self.git(repo, "commit", "-q", "-m", "initial")
        return self.git(repo, "rev-parse", "HEAD")

    def jj_init(self, repo: Path, env: dict[str, str]) -> None:
        subprocess.run(
            ["jj", "--no-pager", "--color=never", "--quiet", "git", "init", "--colocate", str(repo)],
            check=True,
            capture_output=True,
            text=True,
            env=env,
        )

    def init_jj_repo(
        self, repo: Path, env: dict[str, str], *, with_remote: bool = True
    ) -> tuple[Path | None, str]:
        self.jj_init(repo, env)
        (repo / ".gitignore").write_text("*.ignored\n", encoding="utf-8")
        (repo / "tracked.txt").write_text("initial\n", encoding="utf-8")
        self.jj(repo, env, "commit", "-m", "initial")
        base_sha = self.jj(repo, env, "log", "-r", "@-", "--no-graph", "-T", 'commit_id ++ "\\n"')
        bare: Path | None = None
        if with_remote:
            bare = self.temp_dir() / "origin.git"
            subprocess.run(
                ["git", "init", "--bare", "-b", "main", str(bare)],
                check=True,
                capture_output=True,
            )
            self.jj(repo, env, "bookmark", "create", "main", "-r", "@-")
            self.jj(repo, env, "git", "remote", "add", "origin", str(bare))
            self.jj(repo, env, "git", "push", "--bookmark", "main")
        return bare, base_sha

    def run_script(
        self,
        script: Path,
        args: list[str],
        *,
        cwd: Path,
        env: dict[str, str],
        stdin_text: str | None = None,
        shell_bin: str = "bash",
    ) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [shell_bin, str(script), *args],
            cwd=cwd,
            env=env,
            input=stdin_text,
            capture_output=True,
            text=True,
        )

    def make_failing_jj_bin(self, message: str = "stub jj failure") -> Path:
        bin_dir = self.temp_dir() / "stub-jj-bin"
        bin_dir.mkdir()
        jj_stub = bin_dir / "jj"
        jj_stub.write_text(
            f"#!/usr/bin/env bash\necho {message!r} >&2\nexit 42\n",
            encoding="utf-8",
        )
        jj_stub.chmod(jj_stub.stat().st_mode | stat.S_IEXEC)
        return bin_dir

    def env_without_jj(self, *, denylist: Path | None = None) -> dict[str, str]:
        bin_dir = self.temp_dir() / "no-jj-bin"
        bin_dir.mkdir()
        for tool in ("bash", "sh", "dirname", "git", "mktemp", "tr", "grep", "awk", "sed"):
            resolved = shutil.which(tool, path=TEST_PATH)
            self.assertIsNotNone(resolved, f"{tool} must exist on PATH")
            (bin_dir / tool).symlink_to(resolved)
        env = self.base_env(denylist=denylist)
        env["PATH"] = str(bin_dir)
        return env


class PrivateDenylistScanTests(SecretScanTestBase):
    def test_plain_git_tree_detects_tracked_skips_binary_untracked_ignored(self) -> None:
        repo = self.temp_dir() / "repo"
        self.init_git_repo(repo)
        denylist = self.write_denylist()
        env = self.base_env(denylist=denylist)

        (repo / "binary.dat").write_bytes(b"\x00\x01" + SYNTHETIC_MARKER.encode() + b"\x02")
        self.git(repo, "add", "binary.dat")
        self.git(repo, "commit", "-q", "-m", "add binary")

        (repo / "untracked.txt").write_text(f"{SYNTHETIC_MARKER}\n", encoding="utf-8")
        (repo / "skip.ignored").write_text(f"{SYNTHETIC_MARKER}\n", encoding="utf-8")

        clean = self.run_script(PRIVATE_SCAN, ["--tree"], cwd=repo, env=env)
        self.assertEqual(clean.returncode, 0, clean.stderr)

        (repo / "tracked.txt").write_text(f"hit: {SYNTHETIC_MARKER.lower()}\n", encoding="utf-8")
        hit = self.run_script(PRIVATE_SCAN, ["--tree"], cwd=repo, env=env)
        self.assertEqual(hit.returncode, 1)
        self.assertIn("tracked.txt", hit.stderr)
        self.assertNotIn(SYNTHETIC_MARKER, hit.stderr + hit.stdout)
        self.assertNotIn(SYNTHETIC_MARKER.lower(), hit.stderr + hit.stdout)

    def test_missing_or_comments_only_denylist_exits_zero(self) -> None:
        repo = self.temp_dir() / "repo"
        self.init_git_repo(repo)
        (repo / "tracked.txt").write_text(f"{SYNTHETIC_MARKER}\n", encoding="utf-8")

        res_missing = self.run_script(
            PRIVATE_SCAN, ["--tree"], cwd=repo, env=self.base_env(denylist=None)
        )
        self.assertEqual(res_missing.returncode, 0, res_missing.stderr)

        comments_only = self.write_denylist(["# comment only", "", "   # indented"])
        res_comments = self.run_script(
            PRIVATE_SCAN, ["--tree"], cwd=repo, env=self.base_env(denylist=comments_only)
        )
        self.assertEqual(res_comments.returncode, 0, res_comments.stderr)

    def test_plain_git_staged_and_stdin_ignore_removed_lines(self) -> None:
        repo = self.temp_dir() / "repo"
        self.init_git_repo(repo)
        denylist = self.write_denylist()
        env = self.base_env(denylist=denylist)

        # Commit a line with the marker, then stage its removal.
        (repo / "tracked.txt").write_text(f"{SYNTHETIC_MARKER}\nkeep\n", encoding="utf-8")
        self.git(repo, "add", "tracked.txt")
        self.git(repo, "commit", "-q", "-m", "seed marker")
        (repo / "tracked.txt").write_text("keep\n", encoding="utf-8")
        self.git(repo, "add", "tracked.txt")

        res_removed = self.run_script(PRIVATE_SCAN, ["--staged"], cwd=repo, env=env)
        self.assertEqual(res_removed.returncode, 0, res_removed.stderr)

        (repo / "added.txt").write_text(f"new {SYNTHETIC_MARKER}\n", encoding="utf-8")
        self.git(repo, "add", "added.txt")
        res_added = self.run_script(PRIVATE_SCAN, ["--staged"], cwd=repo, env=env)
        self.assertEqual(res_added.returncode, 1)
        self.assertIn("added.txt", res_added.stderr)

        res_stdin_clean = self.run_script(
            PRIVATE_SCAN, ["--stdin", "commit message"], cwd=repo, env=env, stdin_text="clean\n"
        )
        self.assertEqual(res_stdin_clean.returncode, 0, res_stdin_clean.stderr)

        res_stdin_hit = self.run_script(
            PRIVATE_SCAN,
            ["--stdin", "commit message"],
            cwd=repo,
            env=env,
            stdin_text=f"bad {SYNTHETIC_MARKER}\n",
        )
        self.assertEqual(res_stdin_hit.returncode, 1)
        self.assertIn("commit message", res_stdin_hit.stderr)
        self.assertNotIn(SYNTHETIC_MARKER, res_stdin_hit.stderr + res_stdin_hit.stdout)

    @unittest.skipUnless(JJ_BIN, "jj not installed")
    def test_colocated_jj_tree_scan_handles_new_deleted_special_names_symlinks_and_config(
        self,
    ) -> None:
        repo = self.temp_dir() / "jjrepo"
        cfg = self.write_jj_config('[ui]\ncolor = "always"\npaginate = "auto"\n')
        denylist = self.write_denylist()
        env = self.base_env(denylist=denylist, jj_config=cfg)

        self.jj_init(repo, env)
        (repo / ".gitignore").write_text("*.ignored\n", encoding="utf-8")
        (repo / "deleted.txt").write_text(f"{SYNTHETIC_MARKER}\n", encoding="utf-8")
        (repo / "bin.dat").write_bytes(b"\x00\x01" + SYNTHETIC_MARKER.encode() + b"\x02")
        (repo / "secret_target.txt").write_text("clean\n", encoding="utf-8")
        self.jj(repo, env, "commit", "-m", "base")

        # Delete the file that held the marker in @-, add ignored + binary + symlink to a dirty target.
        (repo / "deleted.txt").unlink()
        (repo / "skip.ignored").write_text(f"{SYNTHETIC_MARKER}\n", encoding="utf-8")
        outside_secret = self.temp_dir() / "outside.txt"
        outside_secret.write_text(f"{SYNTHETIC_MARKER}\n", encoding="utf-8")
        (repo / "link_to_secret.txt").symlink_to(outside_secret)

        clean_res = self.run_script(PRIVATE_SCAN, ["--tree"], cwd=repo, env=env)
        self.assertEqual(clean_res.returncode, 0, clean_res.stderr)

        # Add brand new files in @ (including spaces and leading `-`) before `jj new`.
        (repo / "new_in_at.txt").write_text(f"{SYNTHETIC_MARKER}\n", encoding="utf-8")
        (repo / "sub dir").mkdir()
        (repo / "sub dir" / "-weird name.txt").write_text(
            f"{SYNTHETIC_MARKER}\n", encoding="utf-8"
        )
        hit_res = self.run_script(PRIVATE_SCAN, ["--tree"], cwd=repo, env=env)
        self.assertEqual(hit_res.returncode, 1)
        self.assertIn("new_in_at.txt", hit_res.stderr)
        self.assertIn("sub dir/-weird name.txt", hit_res.stderr)
        self.assertNotIn(SYNTHETIC_MARKER, hit_res.stderr + hit_res.stdout)

        # Respect [snapshot] auto-track = "none()" when a fresh untracked file has a marker.
        (repo / "new_in_at.txt").unlink()
        (repo / "sub dir" / "-weird name.txt").unlink()
        self.jj(repo, env, "status")  # snapshot removals
        cfg.write_text(
            '[user]\nname = "Test"\nemail = "test@example.com"\n'
            '[snapshot]\nauto-track = "none()"\n',
            encoding="utf-8",
        )
        (repo / "untracked_under_none.txt").write_text(f"{SYNTHETIC_MARKER}\n", encoding="utf-8")
        auto_track_none_res = self.run_script(PRIVATE_SCAN, ["--tree"], cwd=repo, env=env)
        self.assertEqual(auto_track_none_res.returncode, 0, auto_track_none_res.stderr)

    def test_jj_stub_failure_fails_closed_and_missing_jj_falls_back_to_git(self) -> None:
        repo = self.temp_dir() / "repo"
        self.init_git_repo(repo)
        (repo / ".jj").mkdir()
        denylist = self.write_denylist()

        stub_bin = self.make_failing_jj_bin("jj file list boom")
        fail_env = self.base_env(
            denylist=denylist, extra={"PATH": f"{stub_bin}:{TEST_PATH}"}
        )
        res_fail = self.run_script(PRIVATE_SCAN, ["--tree"], cwd=repo, env=fail_env)
        self.assertNotEqual(res_fail.returncode, 0)
        self.assertIn("jj file list failed", res_fail.stderr)

        no_jj_env = self.env_without_jj(denylist=denylist)
        res_clean = self.run_script(PRIVATE_SCAN, ["--tree"], cwd=repo, env=no_jj_env)
        self.assertEqual(res_clean.returncode, 0, res_clean.stderr)

        (repo / "tracked.txt").write_text(f"{SYNTHETIC_MARKER}\n", encoding="utf-8")
        res_hit = self.run_script(PRIVATE_SCAN, ["--tree"], cwd=repo, env=no_jj_env)
        self.assertEqual(res_hit.returncode, 1)
        self.assertIn("tracked.txt", res_hit.stderr)


@unittest.skipUnless(GITLEAKS_BIN, "gitleaks not installed")
class GitleaksScanTests(SecretScanTestBase):
    def test_plain_git_modes_and_version_check(self) -> None:
        repo = self.temp_dir() / "repo"
        base_sha = self.init_git_repo(repo)
        self.write_gitleaks_files(repo, base_sha)
        self.git(repo, "add", ".gitleaks.toml", ".gitleaks-scanned")
        self.git(repo, "commit", "-q", "-m", "add gitleaks config")
        main_sha = self.git(repo, "rev-parse", "HEAD")

        # Set stale origin/main behind upstream/main so --branch prefers upstream/main.
        self.git(repo, "update-ref", "refs/remotes/origin/main", base_sha)
        self.git(repo, "update-ref", "refs/remotes/upstream/main", main_sha)

        env = self.base_env()

        # Leak in origin/main..upstream/main would trip if origin/main were chosen, so put clean commit on main
        # and make a branch ahead of upstream/main with a staged leak.
        self.git(repo, "checkout", "-q", "-b", "feature")
        (repo / "feature.txt").write_text("clean\n", encoding="utf-8")
        self.git(repo, "add", "feature.txt")
        self.git(repo, "commit", "-q", "-m", "clean feature")

        clean_branch = self.run_script(GITLEAKS_SCAN, ["--branch"], cwd=repo, env=env)
        self.assertEqual(clean_branch.returncode, 0, clean_branch.stderr + clean_branch.stdout)

        # Put leak on origin/main..upstream/main side to prove upstream/main is preferred over stale origin/main.
        self.git(repo, "checkout", "-q", "--detach", base_sha)
        (repo / "stale.txt").write_text(f"{SYNTHETIC_EMAIL}\n", encoding="utf-8")
        self.git(repo, "add", "stale.txt")
        self.git(repo, "commit", "-q", "-m", "stale leak")
        stale_sha = self.git(repo, "rev-parse", "HEAD")
        self.git(repo, "update-ref", "refs/remotes/origin/main", stale_sha)
        self.git(repo, "checkout", "-q", "feature")
        # Reparent feature onto upstream/main; stale_sha is NOT an ancestor of feature,
        # while merge-base with upstream/main is main_sha (not base_sha).
        res_upstream = self.run_script(GITLEAKS_SCAN, ["--branch"], cwd=repo, env=env)
        self.assertEqual(res_upstream.returncode, 0, res_upstream.stderr)
        self.assertIn(f"Scanning {main_sha[:7]}..", res_upstream.stdout)

        # --staged and --branch catch staged secret.
        (repo / "staged_secret.txt").write_text(f"{SYNTHETIC_EMAIL}\n", encoding="utf-8")
        self.git(repo, "add", "staged_secret.txt")
        res_staged = self.run_script(GITLEAKS_SCAN, ["--staged"], cwd=repo, env=env)
        self.assertEqual(res_staged.returncode, 1)
        res_branch_staged = self.run_script(GITLEAKS_SCAN, ["--branch"], cwd=repo, env=env)
        self.assertEqual(res_branch_staged.returncode, 1)

        # Commit the leak: range, --incremental, and --branch catch it.
        self.git(repo, "commit", "-q", "-m", "commit leak")
        head_sha = self.git(repo, "rev-parse", "HEAD")
        self.assertEqual(
            self.run_script(GITLEAKS_SCAN, [f"{main_sha}..{head_sha}"], cwd=repo, env=env).returncode,
            1,
        )
        self.assertEqual(
            self.run_script(GITLEAKS_SCAN, ["--incremental"], cwd=repo, env=env).returncode, 1
        )
        self.assertEqual(
            self.run_script(GITLEAKS_SCAN, ["--branch"], cwd=repo, env=env).returncode, 1
        )

        # Version mismatch fails closed on --branch, --incremental, and range, while --staged still works.
        self.write_gitleaks_files(repo, main_sha, version="0.0.0-mismatch")
        for args in (["--branch"], ["--incremental"], [f"{main_sha}..{head_sha}"]):
            res_ver = self.run_script(GITLEAKS_SCAN, args, cwd=repo, env=env)
            self.assertEqual(res_ver.returncode, 1)
            self.assertIn("0.0.0-mismatch", res_ver.stderr)
        # Clean repo + stage a clean file -> --staged still runs without baseline version check.
        (repo / "clean2.txt").write_text("ok\n", encoding="utf-8")
        self.git(repo, "add", "clean2.txt")
        self.assertEqual(
            self.run_script(GITLEAKS_SCAN, ["--staged"], cwd=repo, env=env).returncode, 0
        )

    def test_plain_git_branch_unborn_head_catches_staged_secret(self) -> None:
        repo = self.temp_dir() / "unborn"
        repo.mkdir()
        self.git(repo, "init", "-q", "-b", "main")
        self.write_gitleaks_files(repo, "0" * 40)
        (repo / "secret.txt").write_text(f"{SYNTHETIC_EMAIL}\n", encoding="utf-8")
        self.git(repo, "add", ".gitleaks.toml", ".gitleaks-scanned", "secret.txt")
        res = self.run_script(GITLEAKS_SCAN, ["--branch"], cwd=repo, env=self.base_env())
        self.assertEqual(res.returncode, 1)

    @unittest.skipUnless(JJ_BIN, "jj not installed")
    def test_colocated_jj_branch_stack_merge_incremental_and_abandon(self) -> None:
        repo = self.temp_dir() / "jjrepo"
        cfg = self.write_jj_config('[ui]\ncolor = "always"\npaginate = "auto"\n')
        env = self.base_env(jj_config=cfg)
        _, base_sha = self.init_jj_repo(repo, env, with_remote=True)
        self.write_gitleaks_files(repo, base_sha)
        self.jj(repo, env, "commit", "-m", "baseline")
        self.jj(repo, env, "bookmark", "move", "main", "--to", "@-")
        self.jj(repo, env, "git", "push", "--bookmark", "main")
        main_sha = self.jj(repo, env, "log", "-r", "trunk()", "--no-graph", "-T", 'commit_id ++ "\\n"')

        # Clean @ passes --branch and --incremental.
        self.assertEqual(
            self.run_script(GITLEAKS_SCAN, ["--branch"], cwd=repo, env=env).returncode, 0
        )
        self.assertEqual(
            self.run_script(GITLEAKS_SCAN, ["--incremental"], cwd=repo, env=env).returncode, 0
        )

        # Un-bookmarked @ with new secret file fails both --branch and --incremental.
        (repo / "leak_at.txt").write_text(f"{SYNTHETIC_EMAIL}\n", encoding="utf-8")
        self.assertEqual(
            self.run_script(GITLEAKS_SCAN, ["--branch"], cwd=repo, env=env).returncode, 1
        )
        self.assertEqual(
            self.run_script(GITLEAKS_SCAN, ["--incremental"], cwd=repo, env=env).returncode, 1
        )

        # Stack another clean commit on top -> --branch still catches leak in earlier commit of mutable() & ::@.
        self.jj(repo, env, "commit", "-m", "leak commit")
        (repo / "clean_top.txt").write_text("clean\n", encoding="utf-8")
        self.assertEqual(
            self.run_script(GITLEAKS_SCAN, ["--branch"], cwd=repo, env=env).returncode, 1
        )

        # Abandon the leak stack -> abandoned commit stays in refs/jj/keep/*, must NOT fail --branch or --incremental.
        self.jj(repo, env, "abandon", "trunk()..@")
        self.assertEqual(
            self.run_script(GITLEAKS_SCAN, ["--branch"], cwd=repo, env=env).returncode, 0
        )
        self.assertEqual(
            self.run_script(GITLEAKS_SCAN, ["--incremental"], cwd=repo, env=env).returncode, 0
        )

        # Merge commit introducing a secret only during merge resolution.
        (repo / "side1.txt").write_text("s1\n", encoding="utf-8")
        self.jj(repo, env, "commit", "-m", "side1")
        side1 = self.jj(repo, env, "log", "-r", "@-", "--no-graph", "-T", 'commit_id ++ "\\n"')
        self.jj(repo, env, "new", main_sha)
        (repo / "side2.txt").write_text("s2\n", encoding="utf-8")
        self.jj(repo, env, "commit", "-m", "side2")
        side2 = self.jj(repo, env, "log", "-r", "@-", "--no-graph", "-T", 'commit_id ++ "\\n"')
        self.jj(repo, env, "new", side1, side2, "-m", "merge sides")
        (repo / "merge_resolution.txt").write_text(f"{SYNTHETIC_EMAIL_2}\n", encoding="utf-8")
        self.assertEqual(
            self.run_script(GITLEAKS_SCAN, ["--branch"], cwd=repo, env=env).returncode, 1
        )

    @unittest.skipUnless(JJ_BIN, "jj not installed")
    def test_colocated_jj_without_remote_scans_from_root(self) -> None:
        repo = self.temp_dir() / "jj_noremote"
        cfg = self.write_jj_config()
        env = self.base_env(jj_config=cfg)
        _, base_sha = self.init_jj_repo(repo, env, with_remote=False)
        self.write_gitleaks_files(repo, base_sha)

        (repo / "root_leak.txt").write_text(f"{SYNTHETIC_EMAIL}\n", encoding="utf-8")
        self.assertEqual(
            self.run_script(GITLEAKS_SCAN, ["--branch"], cwd=repo, env=env).returncode, 1
        )

        (repo / "root_leak.txt").write_text("clean\n", encoding="utf-8")
        self.assertEqual(
            self.run_script(GITLEAKS_SCAN, ["--branch"], cwd=repo, env=env).returncode, 0
        )

    @unittest.skipUnless(JJ_BIN, "jj not installed")
    def test_colocated_jj_mutable_only_skips_tag_and_custom_immutable_ancestors(
        self,
    ) -> None:
        # 1. Non-trunk immutable ancestor via Git tag.
        repo = self.temp_dir() / "jj_immut_tag"
        cfg = self.write_jj_config()
        denylist = self.write_denylist()
        env = self.base_env(denylist=denylist, jj_config=cfg)
        _, base_sha = self.init_jj_repo(repo, env, with_remote=True)
        self.write_gitleaks_files(repo, base_sha)
        self.jj(repo, env, "commit", "-m", "baseline")
        self.jj(repo, env, "bookmark", "move", "main", "--to", "@-")
        self.jj(repo, env, "git", "push", "--bookmark", "main")

        (repo / "immut_leak.txt").write_text(f"{SYNTHETIC_EMAIL}\n", encoding="utf-8")
        self.jj(repo, env, "commit", "-m", f"immutable base {SYNTHETIC_MARKER}")
        immut_sha = self.jj(
            repo, env, "log", "-r", "@-", "--no-graph", "-T", 'commit_id ++ "\\n"'
        )
        self.git(repo, "tag", "v-immut-base", immut_sha)

        (repo / "mutable_work.txt").write_text("clean\n", encoding="utf-8")
        self.jj(repo, env, "describe", "-m", "feat: clean mutable child")

        res_gitleaks = self.run_script(
            GITLEAKS_SCAN, ["--branch"], cwd=repo, env=env, shell_bin="/bin/bash"
        )
        self.assertEqual(res_gitleaks.returncode, 0, res_gitleaks.stderr + res_gitleaks.stdout)
        self.assertIn(f"Scanning jj mutable() & ::@ ({immut_sha[:7]}..", res_gitleaks.stdout)

        res_scan = self.run_script(
            SCAN_BRANCH, [], cwd=repo, env=env, shell_bin="/bin/bash"
        )
        self.assertEqual(res_scan.returncode, 0, res_scan.stderr + res_scan.stdout)

        # Leak in @ still fails gitleaks-scan.sh --branch.
        (repo / "new_leak.txt").write_text(f"{SYNTHETIC_EMAIL_2}\n", encoding="utf-8")
        self.assertEqual(
            self.run_script(
                GITLEAKS_SCAN, ["--branch"], cwd=repo, env=env, shell_bin="/bin/bash"
            ).returncode,
            1,
        )
        (repo / "new_leak.txt").unlink()

        # Denylist marker in @'s commit description still fails scan-branch.sh.
        self.jj(repo, env, "describe", "-m", f"feat: {SYNTHETIC_MARKER}")
        res_desc = self.run_script(
            SCAN_BRANCH, [], cwd=repo, env=env, shell_bin="/bin/bash"
        )
        self.assertEqual(res_desc.returncode, 1)
        self.assertIn("branch commit descriptions (mutable() & ::@)", res_desc.stderr)

        # 2. Non-trunk immutable ancestor via custom revset-aliases."immutable_heads()".
        repo2 = self.temp_dir() / "jj_immut_custom"
        cfg2 = self.write_jj_config(
            '[revset-aliases]\n'
            '"immutable_heads()" = \'builtin_immutable_heads() | bookmarks(exact:"frozen-base")\'\n'
        )
        env2 = self.base_env(denylist=denylist, jj_config=cfg2)
        _, base_sha2 = self.init_jj_repo(repo2, env2, with_remote=True)
        self.write_gitleaks_files(repo2, base_sha2)
        self.jj(repo2, env2, "commit", "-m", "baseline")
        self.jj(repo2, env2, "bookmark", "move", "main", "--to", "@-")
        self.jj(repo2, env2, "git", "push", "--bookmark", "main")

        (repo2 / "custom_leak.txt").write_text(f"{SYNTHETIC_EMAIL}\n", encoding="utf-8")
        self.jj(repo2, env2, "commit", "-m", f"custom base {SYNTHETIC_MARKER}")
        self.jj(repo2, env2, "bookmark", "create", "frozen-base", "-r", "@-")
        custom_sha = self.jj(
            repo2, env2, "log", "-r", "@-", "--no-graph", "-T", 'commit_id ++ "\\n"'
        )

        (repo2 / "child.txt").write_text("clean\n", encoding="utf-8")
        self.jj(repo2, env2, "describe", "-m", "feat: clean child")

        res_custom = self.run_script(
            GITLEAKS_SCAN, ["--branch"], cwd=repo2, env=env2, shell_bin="/bin/bash"
        )
        self.assertEqual(res_custom.returncode, 0, res_custom.stderr + res_custom.stdout)
        self.assertIn(f"Scanning jj mutable() & ::@ ({custom_sha[:7]}..", res_custom.stdout)

        res_custom_branch = self.run_script(
            SCAN_BRANCH, [], cwd=repo2, env=env2, shell_bin="/bin/bash"
        )
        self.assertEqual(
            res_custom_branch.returncode, 0, res_custom_branch.stderr + res_custom_branch.stdout
        )

    @unittest.skipUnless(JJ_BIN, "jj not installed")
    def test_colocated_jj_empty_mutable_set_skips_history_and_descriptions(self) -> None:
        repo = self.temp_dir() / "jj_immut_at"
        cfg = self.write_jj_config()
        denylist = self.write_denylist()
        env = self.base_env(denylist=denylist, jj_config=cfg)
        _, base_sha = self.init_jj_repo(repo, env, with_remote=True)
        self.write_gitleaks_files(repo, base_sha)
        self.jj(repo, env, "commit", "-m", "baseline")
        self.jj(repo, env, "bookmark", "move", "main", "--to", "@-")
        self.jj(repo, env, "git", "push", "--bookmark", "main")

        (repo / "immut_at_leak.txt").write_text(f"{SYNTHETIC_EMAIL}\n", encoding="utf-8")
        self.jj(repo, env, "commit", "-m", f"immutable @ {SYNTHETIC_MARKER}")
        immut_sha = self.jj(
            repo, env, "log", "-r", "@-", "--no-graph", "-T", 'commit_id ++ "\\n"'
        )
        self.git(repo, "tag", "v-immut-at", immut_sha)
        self.jj(repo, env, "edit", "--ignore-immutable", immut_sha)

        res_gl = self.run_script(
            GITLEAKS_SCAN, ["--branch"], cwd=repo, env=env, shell_bin="/bin/bash"
        )
        self.assertEqual(res_gl.returncode, 0, res_gl.stderr + res_gl.stdout)
        self.assertIn("No mutable jj commits on @", res_gl.stdout)

        res_sb = self.run_script(
            SCAN_BRANCH, [], cwd=repo, env=env, shell_bin="/bin/bash"
        )
        self.assertEqual(res_sb.returncode, 0, res_sb.stderr + res_sb.stdout)

        # Dirtying an immutable @ auto-creates a mutable child on snapshot and catches leaks there.
        (repo / "dirty_on_immut.txt").write_text(f"{SYNTHETIC_EMAIL_2}\n", encoding="utf-8")
        res_dirty = self.run_script(
            GITLEAKS_SCAN, ["--branch"], cwd=repo, env=env, shell_bin="/bin/bash"
        )
        self.assertEqual(res_dirty.returncode, 1, res_dirty.stderr + res_dirty.stdout)

    @unittest.skipUnless(JJ_BIN, "jj not installed")
    def test_colocated_jj_multi_parent_mutable_roots_and_direct_immutable_merge(
        self,
    ) -> None:
        # 1. Multi-parent mutable roots: two incomparable immutable commits whose
        # historical leaks were deleted before their immutable tips (so first-parent
        # merge diffing does not re-introduce the other side's deleted file).
        repo = self.temp_dir() / "jj_multi_root"
        cfg = self.write_jj_config()
        env = self.base_env(jj_config=cfg)
        _, base_sha = self.init_jj_repo(repo, env, with_remote=True)
        self.write_gitleaks_files(repo, base_sha)
        self.jj(repo, env, "commit", "-m", "baseline")
        self.jj(repo, env, "bookmark", "move", "main", "--to", "@-")
        self.jj(repo, env, "git", "push", "--bookmark", "main")
        root_base = self.jj(
            repo, env, "log", "-r", "trunk()", "--no-graph", "-T", 'commit_id ++ "\\n"'
        )

        # Side 1: leak -> delete -> push main@origin (immutable I1).
        (repo / "i1_leak.txt").write_text(f"{SYNTHETIC_EMAIL}\n", encoding="utf-8")
        self.jj(repo, env, "commit", "-m", "i1 leak")
        (repo / "i1_leak.txt").unlink()
        self.jj(repo, env, "commit", "-m", "i1 clean tip")
        i1_sha = self.jj(repo, env, "log", "-r", "@-", "--no-graph", "-T", 'commit_id ++ "\\n"')
        self.jj(repo, env, "bookmark", "move", "main", "--to", i1_sha)
        self.jj(repo, env, "git", "push", "--bookmark", "main")

        # Side 2 from root_base: leak -> delete -> tag (immutable I2).
        self.jj(repo, env, "new", root_base)
        (repo / "i2_leak.txt").write_text(f"{SYNTHETIC_EMAIL_2}\n", encoding="utf-8")
        self.jj(repo, env, "commit", "-m", "i2 leak")
        (repo / "i2_leak.txt").unlink()
        self.jj(repo, env, "commit", "-m", "i2 clean tip")
        i2_sha = self.jj(repo, env, "log", "-r", "@-", "--no-graph", "-T", 'commit_id ++ "\\n"')
        self.git(repo, "tag", "v-immut-side2", i2_sha)

        # Mutable M1 on I1, mutable M2 on I2, merge @ = (M1, M2).
        self.jj(repo, env, "new", i1_sha)
        (repo / "m1.txt").write_text("m1\n", encoding="utf-8")
        self.jj(repo, env, "commit", "-m", "m1")
        m1_sha = self.jj(repo, env, "log", "-r", "@-", "--no-graph", "-T", 'commit_id ++ "\\n"')

        self.jj(repo, env, "new", i2_sha)
        (repo / "m2.txt").write_text("m2\n", encoding="utf-8")
        self.jj(repo, env, "commit", "-m", "m2")
        m2_sha = self.jj(repo, env, "log", "-r", "@-", "--no-graph", "-T", 'commit_id ++ "\\n"')

        self.jj(repo, env, "new", m1_sha, m2_sha, "-m", "merge m1 m2")
        res_clean = self.run_script(
            GITLEAKS_SCAN, ["--branch"], cwd=repo, env=env, shell_bin="/bin/bash"
        )
        self.assertEqual(res_clean.returncode, 0, res_clean.stderr + res_clean.stdout)
        self.assertIn("Scanning jj mutable() & ::@ (to ", res_clean.stdout)

        (repo / "merge_secret.txt").write_text(f"{SYNTHETIC_EMAIL}\n", encoding="utf-8")
        self.assertEqual(
            self.run_script(
                GITLEAKS_SCAN, ["--branch"], cwd=repo, env=env, shell_bin="/bin/bash"
            ).returncode,
            1,
        )

        # 2. Non-root mutable commit merging an immutable commit directly:
        # base -> I2_leak -> I2 (tagged), base -> M1 (sole mutable root), @ = (M1, I2).
        repo2 = self.temp_dir() / "jj_direct_immut_merge"
        env2 = self.base_env(jj_config=cfg)
        _, base_sha2 = self.init_jj_repo(repo2, env2, with_remote=True)
        self.write_gitleaks_files(repo2, base_sha2)
        self.jj(repo2, env2, "commit", "-m", "baseline")
        self.jj(repo2, env2, "bookmark", "move", "main", "--to", "@-")
        self.jj(repo2, env2, "git", "push", "--bookmark", "main")
        root_base2 = self.jj(
            repo2, env2, "log", "-r", "trunk()", "--no-graph", "-T", 'commit_id ++ "\\n"'
        )

        (repo2 / "old_leak.txt").write_text(f"{SYNTHETIC_EMAIL_2}\n", encoding="utf-8")
        self.jj(repo2, env2, "commit", "-m", "old leak")
        (repo2 / "old_leak.txt").unlink()
        self.jj(repo2, env2, "commit", "-m", "clean immutable merge parent")
        immut_merge_sha = self.jj(
            repo2, env2, "log", "-r", "@-", "--no-graph", "-T", 'commit_id ++ "\\n"'
        )
        self.git(repo2, "tag", "v-immut-merge", immut_merge_sha)

        self.jj(repo2, env2, "new", root_base2)
        (repo2 / "m1.txt").write_text("m1\n", encoding="utf-8")
        self.jj(repo2, env2, "commit", "-m", "m1")
        m1_only = self.jj(
            repo2, env2, "log", "-r", "@-", "--no-graph", "-T", 'commit_id ++ "\\n"'
        )

        self.jj(repo2, env2, "new", m1_only, immut_merge_sha, "-m", "merge m1 and immutable")
        res_direct = self.run_script(
            GITLEAKS_SCAN, ["--branch"], cwd=repo2, env=env2, shell_bin="/bin/bash"
        )
        self.assertEqual(res_direct.returncode, 0, res_direct.stderr + res_direct.stdout)
        self.assertIn(
            f"Scanning jj mutable() & ::@ ({immut_merge_sha[:7]}..", res_direct.stdout
        )

        (repo2 / "new_merge_leak.txt").write_text(f"{SYNTHETIC_EMAIL}\n", encoding="utf-8")
        self.assertEqual(
            self.run_script(
                GITLEAKS_SCAN, ["--branch"], cwd=repo2, env=env2, shell_bin="/bin/bash"
            ).returncode,
            1,
        )

    def test_jj_stub_failure_and_invalid_sha_in_mutable_helpers_fail_closed(self) -> None:
        repo = self.temp_dir() / "repo"
        head = self.init_git_repo(repo)
        self.write_gitleaks_files(repo, head)
        (repo / ".jj").mkdir()

        def make_stateful_jj_stub(responses: list[tuple[int, str]]) -> Path:
            bin_dir = self.temp_dir() / f"stub-jj-{len(list(self.temp_dir().iterdir()))}"
            bin_dir.mkdir(parents=True, exist_ok=True)
            counter = bin_dir / "count"
            counter.write_text("0\n", encoding="utf-8")
            script = bin_dir / "jj"
            arms = "\n".join(
                f'  {idx}) printf \'%s\\n\' {out!r}; exit {code} ;;'
                for idx, (code, out) in enumerate(responses, start=1)
            )
            script.write_text(
                "#!/usr/bin/env bash\n"
                f"COUNTER={str(counter)!r}\n"
                'n=$(cat "$COUNTER")\n'
                'n=$((n + 1))\n'
                'printf \'%s\\n\' "$n" >"$COUNTER"\n'
                'case "$n" in\n'
                f"{arms}\n"
                "  *) exit 99 ;;\n"
                "esac\n",
                encoding="utf-8",
            )
            script.chmod(script.stat().st_mode | stat.S_IEXEC)
            return bin_dir

        cases = [
            (
                [(0, head), (42, "boom heads")],
                "cannot resolve jj mutable() & ::@",
            ),
            (
                [(0, head), (0, head), (42, "boom bases")],
                "cannot resolve jj mutable base commits",
            ),
            (
                [(0, head), (0, "not-a-sha")],
                "invalid jj commit ID",
            ),
            (
                [(0, head), (0, f"{head}\n{head}")],
                "invalid jj commit ID",
            ),
            (
                [(0, head), (0, head), (0, "not-a-sha")],
                "invalid jj commit ID",
            ),
        ]
        for responses, expected_err in cases:
            stub_bin = make_stateful_jj_stub(responses)
            fail_env = self.base_env(extra={"PATH": f"{stub_bin}:{TEST_PATH}"})
            res = self.run_script(
                GITLEAKS_SCAN, ["--branch"], cwd=repo, env=fail_env, shell_bin="/bin/bash"
            )
            self.assertEqual(res.returncode, 1, res.stderr + res.stdout)
            self.assertIn(expected_err, res.stderr)

    def test_jj_stub_failure_fails_closed(self) -> None:
        repo = self.temp_dir() / "repo"
        head = self.init_git_repo(repo)
        self.write_gitleaks_files(repo, head)
        (repo / ".jj").mkdir()

        stub_bin = self.make_failing_jj_bin("jj log boom")
        fail_env = self.base_env(extra={"PATH": f"{stub_bin}:{TEST_PATH}"})
        for args in (["--branch"], ["--incremental"]):
            res = self.run_script(GITLEAKS_SCAN, args, cwd=repo, env=fail_env)
            self.assertEqual(res.returncode, 1)


@unittest.skipUnless(GITLEAKS_BIN, "gitleaks not installed")
class ScanBranchAndHookTests(SecretScanTestBase):
    @unittest.skipUnless(JJ_BIN, "jj not installed")
    def test_scan_branch_jj_workflow_under_system_bash(self) -> None:
        repo = self.temp_dir() / "jjrepo"
        cfg = self.write_jj_config()
        denylist = self.write_denylist()
        env = self.base_env(denylist=denylist, jj_config=cfg)
        _, base_sha = self.init_jj_repo(repo, env, with_remote=True)
        self.write_gitleaks_files(repo, base_sha)
        self.jj(repo, env, "commit", "-m", "baseline")
        self.jj(repo, env, "bookmark", "move", "main", "--to", "@-")
        self.jj(repo, env, "git", "push", "--bookmark", "main")

        # Clean branch passes under macOS /bin/bash.
        clean = self.run_script(SCAN_BRANCH, [], cwd=repo, env=env, shell_bin="/bin/bash")
        self.assertEqual(clean.returncode, 0, clean.stderr + clean.stdout)

        # Credential in @ fails.
        (repo / "cred.txt").write_text(f"{SYNTHETIC_EMAIL}\n", encoding="utf-8")
        self.assertEqual(
            self.run_script(SCAN_BRANCH, [], cwd=repo, env=env, shell_bin="/bin/bash").returncode,
            1,
        )
        (repo / "cred.txt").unlink()

        # Denylist string in new file in @ fails.
        (repo / "note.txt").write_text(f"{SYNTHETIC_MARKER}\n", encoding="utf-8")
        res_tree = self.run_script(SCAN_BRANCH, [], cwd=repo, env=env, shell_bin="/bin/bash")
        self.assertEqual(res_tree.returncode, 1)
        self.assertIn("note.txt", res_tree.stderr)
        (repo / "note.txt").unlink()

        # Denylist string in commit description in mutable() & ::@ fails, then passes once described away.
        (repo / "work.txt").write_text("ok\n", encoding="utf-8")
        self.jj(repo, env, "describe", "-m", f"feat: {SYNTHETIC_MARKER}")
        res_desc = self.run_script(SCAN_BRANCH, [], cwd=repo, env=env, shell_bin="/bin/bash")
        self.assertEqual(res_desc.returncode, 1)
        self.assertIn("branch commit descriptions", res_desc.stderr)

        self.jj(repo, env, "describe", "-m", "feat: clean description")
        self.assertEqual(
            self.run_script(SCAN_BRANCH, [], cwd=repo, env=env, shell_bin="/bin/bash").returncode,
            0,
        )

        # Reintroduce a bad commit and abandon it -> clean again.
        self.jj(repo, env, "new")
        (repo / "bad.txt").write_text(f"{SYNTHETIC_EMAIL}\n", encoding="utf-8")
        self.assertEqual(
            self.run_script(SCAN_BRANCH, [], cwd=repo, env=env, shell_bin="/bin/bash").returncode,
            1,
        )
        self.jj(repo, env, "abandon")
        self.assertEqual(
            self.run_script(SCAN_BRANCH, [], cwd=repo, env=env, shell_bin="/bin/bash").returncode,
            0,
        )

    def test_scan_branch_plain_git_catches_history_staged_tree_msg_and_no_sigpipe(self) -> None:
        repo = self.temp_dir() / "gitrepo"
        base_sha = self.init_git_repo(repo)
        self.write_gitleaks_files(repo, base_sha)
        self.git(repo, "add", ".gitleaks.toml", ".gitleaks-scanned")
        self.git(repo, "commit", "-q", "-m", "baseline")
        main_sha = self.git(repo, "rev-parse", "HEAD")
        self.git(repo, "update-ref", "refs/remotes/origin/main", main_sha)

        denylist = self.write_denylist()
        env = self.base_env(denylist=denylist)

        # Commit a clean change with a huge (>128 KB) commit message and missing denylist -> no SIGPIPE.
        self.git(repo, "checkout", "-q", "-b", "branch")
        (repo / "large.txt").write_text("clean\n", encoding="utf-8")
        self.git(repo, "add", "large.txt")
        huge_msg = "chore: huge commit message\n\n" + ("x" * 200_000)
        self.git(repo, "commit", "-q", "-m", huge_msg)
        no_list_res = self.run_script(
            SCAN_BRANCH, [], cwd=repo, env=self.base_env(denylist=None), shell_bin="/bin/bash"
        )
        self.assertEqual(no_list_res.returncode, 0, no_list_res.stderr + no_list_res.stdout)

        # Clean with denylist active.
        self.assertEqual(
            self.run_script(SCAN_BRANCH, [], cwd=repo, env=env, shell_bin="/bin/bash").returncode,
            0,
        )

        # Staged denylist addition fails.
        (repo / "staged_deny.txt").write_text(f"{SYNTHETIC_MARKER}\n", encoding="utf-8")
        self.git(repo, "add", "staged_deny.txt")
        self.assertEqual(
            self.run_script(SCAN_BRANCH, [], cwd=repo, env=env, shell_bin="/bin/bash").returncode,
            1,
        )
        self.git(repo, "reset", "-q", "HEAD", "--", "staged_deny.txt")
        (repo / "staged_deny.txt").unlink()

        # Staged credential fails.
        (repo / "staged_cred.txt").write_text(f"{SYNTHETIC_EMAIL}\n", encoding="utf-8")
        self.git(repo, "add", "staged_cred.txt")
        self.assertEqual(
            self.run_script(SCAN_BRANCH, [], cwd=repo, env=env, shell_bin="/bin/bash").returncode,
            1,
        )
        self.git(repo, "reset", "-q", "HEAD", "--", "staged_cred.txt")
        (repo / "staged_cred.txt").unlink()

        # Denylisted commit message in base..HEAD fails.
        (repo / "msg_only.txt").write_text("clean\n", encoding="utf-8")
        self.git(repo, "add", "msg_only.txt")
        self.git(repo, "commit", "-q", "-m", f"bad {SYNTHETIC_MARKER}")
        res_msg = self.run_script(SCAN_BRANCH, [], cwd=repo, env=env, shell_bin="/bin/bash")
        self.assertEqual(res_msg.returncode, 1)
        self.assertIn("branch commit descriptions", res_msg.stderr)

    @unittest.skipUnless(JQ_BIN and JJ_BIN, "jq and jj required")
    def test_lint_before_pr_hook_blocks_dirty_branch_and_keeps_stdout_empty(self) -> None:
        repo = self.temp_dir() / "hookrepo"
        cfg = self.write_jj_config()
        denylist = self.write_denylist()
        env = self.base_env(
            denylist=denylist,
            jj_config=cfg,
            extra={"CLAUDE_PROJECT_DIR": str(repo)},
        )
        _, base_sha = self.init_jj_repo(repo, env, with_remote=True)
        self.write_gitleaks_files(repo, base_sha)
        # Copy real secret-scan scripts and a stub Makefile (`lint` prints to stdout to verify 1>&2 redirect).
        shutil.copytree(SECRET_SCAN_DIR, repo / "tools" / "secret-scan", ignore=shutil.ignore_patterns("tests"))
        (repo / "Makefile").write_text("lint:\n\t@echo stub-lint-stdout\n", encoding="utf-8")
        self.jj(repo, env, "commit", "-m", "baseline")
        self.jj(repo, env, "bookmark", "move", "main", "--to", "@-")
        self.jj(repo, env, "git", "push", "--bookmark", "main")

        # 1. Non-`gh pr create` command exits 0 without running scans or lint.
        non_pr_payload = json.dumps({"tool_input": {"command": "git status"}})
        res_skip = self.run_script(
            LINT_BEFORE_PR, [], cwd=self.temp_dir(), env=env, stdin_text=non_pr_payload
        )
        self.assertEqual(res_skip.returncode, 0, res_skip.stderr)
        self.assertEqual(res_skip.stdout, "")

        # 2. Denylisted text in `gh pr create` command exits 2 with BLOCK:.
        bad_cmd_payload = json.dumps(
            {"tool_input": {"command": f'gh pr create --title "t" --body "{SYNTHETIC_MARKER}"'}}
        )
        res_cmd_hit = self.run_script(
            LINT_BEFORE_PR, [], cwd=self.temp_dir(), env=env, stdin_text=bad_cmd_payload
        )
        self.assertEqual(res_cmd_hit.returncode, 2)
        self.assertIn("BLOCK:", res_cmd_hit.stderr)
        self.assertEqual(res_cmd_hit.stdout, "")

        # 3. Clean `gh pr create` with denylisted commit description in mutable() & ::@ exits 2, empty stdout.
        clean_pr_payload = json.dumps(
            {"tool_input": {"command": 'gh pr create --title "chore: test" --body "ok"'}}
        )
        (repo / "work.txt").write_text("ok\n", encoding="utf-8")
        self.jj(repo, env, "describe", "-m", f"chore: {SYNTHETIC_MARKER}")
        res_dirty_branch = self.run_script(
            LINT_BEFORE_PR, [], cwd=self.temp_dir(), env=env, stdin_text=clean_pr_payload
        )
        self.assertEqual(res_dirty_branch.returncode, 2)
        self.assertIn("BLOCK: branch secret/denylist scan failed", res_dirty_branch.stderr)
        self.assertEqual(res_dirty_branch.stdout, "")

        # 4. Clean branch + clean `gh pr create` passes with exit 0 and empty stdout.
        self.jj(repo, env, "describe", "-m", "chore: clean")
        res_clean = self.run_script(
            LINT_BEFORE_PR, [], cwd=self.temp_dir(), env=env, stdin_text=clean_pr_payload
        )
        self.assertEqual(res_clean.returncode, 0, res_clean.stderr)
        self.assertEqual(res_clean.stdout, "")
        self.assertIn("stub-lint-stdout", res_clean.stderr)


if __name__ == "__main__":
    unittest.main()
