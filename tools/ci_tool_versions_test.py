"""Unit tests for the CI tool-version sync gate (`tools/ci_tool_versions.py`)."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

import ci_tool_versions

VALID_PROTOC_ACTION = """name: Install protoc
runs:
  using: composite
  steps:
    - name: Install protoc (Linux / macOS)
      shell: bash
      run: |
        version="$(sed -n 's/^protoc = "\\(.*\\)"$/\\1/p' mise.toml)"
        case "$version/$RUNNER_OS/$RUNNER_ARCH" in
          36.2/Linux/X64)   asset=linux-x86_64; sha=121f6c7afe1d4d0e3ea6aab9432038599250134cbf4474cb1167d2c7decd4278 ;;
          36.2/Linux/ARM64) asset=linux-aarch_64; sha=8b8f18bd2b30346efbc698dd5a73dd7c805f3ef8380f6dfc95c768f3f1852f6a ;;
          36.2/macOS/ARM64) asset=osx-aarch_64; sha=9cd98a532c5c5e0c4161314de0225de27e4c8a323917b6ea7b1b714d3ae23466 ;;
          *) echo "::error::missing"; exit 1 ;;
        esac
    - name: Install protoc (Windows)
      shell: pwsh
      run: |
        $version = (Select-String -Path mise.toml -Pattern '^protoc = "(.*)"$').Matches[0].Groups[1].Value
        $sha = @{ '36.2' = 'f0c128dc0d8492eceece83bb459a4c0e316764b929ffbf1aa416357fd644edd3' }[$version]
        if (-not $sha) { throw "missing" }
"""

VALID_SWIFTFORMAT_WORKFLOW = """jobs:
  swiftformat:
    steps:
      - name: Install swiftformat
        run: |
          version="$(sed -n 's/^swiftformat = "\\(.*\\)"$/\\1/p' mise.toml)"
          case "$version" in
            0.63.0) sha=b4a3cbb8c852a0baaf9adf853e221ff1dabf921a3d8957a602e0bda3af8470f1 ;;
            *) echo "::error::missing"; exit 1 ;;
          esac
"""

VALID_GITLEAKS_WORKFLOW = """jobs:
  gitleaks:
    steps:
      - name: Install gitleaks
        run: |
          version="$(sed -n 's/^gitleaks = "\\(.*\\)"$/\\1/p' mise.toml)"
          case "$version" in
            8.30.1) sha=551f6fc83ea457d62a0d98237cbad105af8d557003051f41f3e7ca7b3f2470eb ;;
            *) echo "::error::missing"; exit 1 ;;
          esac
      - name: Scan
        run: |
          case "$EVENT" in
            pull_request) FROM="$PR_BASE" ;;
            *) FROM="" ;;
          esac
"""


class LoadMiseToolsTests(unittest.TestCase):
    def test_parses_string_and_inline_table_pins(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            mise_toml = Path(tmp) / "mise.toml"
            mise_toml.write_text(
                '[tools]\nprotoc = "36.2"\n'
                '"github:WebAssembly/binaryen" = { version = "133", version_prefix = "version_" }\n'
                'node = "22"\n',
                encoding="utf-8",
            )
            self.assertEqual(
                ci_tool_versions.load_mise_tools(mise_toml),
                {
                    "protoc": "36.2",
                    "github:WebAssembly/binaryen": "133",
                    "node": "22",
                },
            )

    def test_requires_plain_double_quoted_lines_for_sed_parsed_pins(self) -> None:
        tools = {"protoc": "36.2", "swiftformat": "0.63.0", "gitleaks": "8.30.1"}
        valid = '[tools]\nprotoc = "36.2"\nswiftformat = "0.63.0"\ngitleaks = "8.30.1"\n'
        self.assertEqual(ci_tool_versions.check_plain_mise_pins(valid, tools), [])

        invalid = (
            '[tools]\n'
            'protoc = { version = "36.2", os = ["linux"] }\n'
            "swiftformat = '0.63.0'\n"
            'gitleaks = "8.30.1" # comment\n'
        )
        failures = ci_tool_versions.check_plain_mise_pins(invalid, tools)
        self.assertEqual(len(failures), 3, failures)
        self.assertIn("`protoc`", failures[0])
        self.assertIn("`swiftformat`", failures[1])
        self.assertIn("`gitleaks`", failures[2])


class ProtocActionTests(unittest.TestCase):
    def test_valid_action_passes(self) -> None:
        self.assertEqual(
            ci_tool_versions.check_protoc_action(VALID_PROTOC_ACTION, "36.2"),
            [],
        )

    def test_rejects_missing_platform(self) -> None:
        missing_arm = VALID_PROTOC_ACTION.replace(
            "          36.2/Linux/ARM64) asset=linux-aarch_64; sha=8b8f18bd2b30346efbc698dd5a73dd7c805f3ef8380f6dfc95c768f3f1852f6a ;;\n",
            "",
        )
        failures = ci_tool_versions.check_protoc_action(missing_arm, "36.2")
        self.assertTrue(any("Linux/ARM64" in f for f in failures), failures)

    def test_rejects_version_mismatch_and_stale_entry(self) -> None:
        failures = ci_tool_versions.check_protoc_action(VALID_PROTOC_ACTION, "37.0")
        self.assertTrue(any("stale protoc digest" in f for f in failures), failures)
        self.assertTrue(any("missing Windows protoc digest" in f for f in failures), failures)

    def test_rejects_bad_sha_and_missing_guard(self) -> None:
        bad_win = VALID_PROTOC_ACTION.replace(
            "f0c128dc0d8492eceece83bb459a4c0e316764b929ffbf1aa416357fd644edd3",
            "deadbeef",
        ).replace('if (-not $sha) { throw "missing" }', "")
        failures = ci_tool_versions.check_protoc_action(bad_win, "36.2")
        self.assertTrue(any("invalid Windows SHA-256" in f for f in failures), failures)
        self.assertTrue(any("if (-not $sha)" in f for f in failures), failures)

        no_default = VALID_PROTOC_ACTION.replace(
            '          *) echo "::error::missing"; exit 1 ;;\n', ""
        )
        failures_default = ci_tool_versions.check_protoc_action(no_default, "36.2")
        self.assertTrue(any("fail-closed" in f for f in failures_default), failures_default)


class DigestCaseWorkflowTests(unittest.TestCase):
    def test_valid_workflows_pass(self) -> None:
        self.assertEqual(
            ci_tool_versions.check_digest_case_workflow(
                VALID_SWIFTFORMAT_WORKFLOW,
                rel_path=".github/workflows/codegen-lint.yml",
                tool="swiftformat",
                expected_version="0.63.0",
                forbidden_env="SWIFTFORMAT_VERSION",
            ),
            [],
        )
        self.assertEqual(
            ci_tool_versions.check_digest_case_workflow(
                VALID_GITLEAKS_WORKFLOW,
                rel_path=".github/workflows/secret-scan.yml",
                tool="gitleaks",
                expected_version="8.30.1",
                forbidden_env="GITLEAKS_VERSION",
            ),
            [],
        )

    def test_rejects_hardcoded_env_and_version_drift(self) -> None:
        hardcoded = "env:\n  SWIFTFORMAT_VERSION: 0.63.0\n" + VALID_SWIFTFORMAT_WORKFLOW
        failures = ci_tool_versions.check_digest_case_workflow(
            hardcoded,
            rel_path=".github/workflows/codegen-lint.yml",
            tool="swiftformat",
            expected_version="0.64.0",
            forbidden_env="SWIFTFORMAT_VERSION",
        )
        self.assertTrue(any("SWIFTFORMAT_VERSION" in f for f in failures), failures)
        self.assertTrue(any("missing swiftformat digest" in f for f in failures), failures)
        self.assertTrue(any("stale swiftformat digest" in f for f in failures), failures)

    def test_rejects_missing_fail_closed_branch_and_malformed_entry(self) -> None:
        no_default = VALID_GITLEAKS_WORKFLOW.replace(
            '            *) echo "::error::missing"; exit 1 ;;\n', ""
        )
        failures = ci_tool_versions.check_digest_case_workflow(
            no_default,
            rel_path=".github/workflows/secret-scan.yml",
            tool="gitleaks",
            expected_version="8.30.1",
            forbidden_env="GITLEAKS_VERSION",
        )
        self.assertTrue(any("fail-closed" in f for f in failures), failures)

        bad_sha = VALID_SWIFTFORMAT_WORKFLOW.replace(
            "b4a3cbb8c852a0baaf9adf853e221ff1dabf921a3d8957a602e0bda3af8470f1",
            "not-a-sha",
        )
        bad_failures = ci_tool_versions.check_digest_case_workflow(
            bad_sha,
            rel_path=".github/workflows/codegen-lint.yml",
            tool="swiftformat",
            expected_version="0.63.0",
            forbidden_env="SWIFTFORMAT_VERSION",
        )
        self.assertTrue(any("unrecognized or invalid entry" in f for f in bad_failures), bad_failures)

    def test_rejects_missing_mise_toml_lookup(self) -> None:
        no_sed = VALID_SWIFTFORMAT_WORKFLOW.replace("mise.toml", "other.toml")
        failures = ci_tool_versions.check_digest_case_workflow(
            no_sed,
            rel_path=".github/workflows/codegen-lint.yml",
            tool="swiftformat",
            expected_version="0.63.0",
            forbidden_env="SWIFTFORMAT_VERSION",
        )
        self.assertTrue(any("does not read `swiftformat` from mise.toml" in f for f in failures), failures)


class GitleaksBaselineTests(unittest.TestCase):
    def test_matching_version_passes(self) -> None:
        self.assertEqual(
            ci_tool_versions.check_gitleaks_baseline(
                "commit=abc\ndate=2026-11-14\ngitleaks=8.30.1\n",
                "8.30.1",
            ),
            [],
        )

    def test_mismatch_and_missing_line_fail(self) -> None:
        self.assertTrue(
            ci_tool_versions.check_gitleaks_baseline("gitleaks=8.29.0\n", "8.30.1")
        )
        self.assertTrue(
            ci_tool_versions.check_gitleaks_baseline("commit=abc\n", "8.30.1")
        )


class WorkflowActionsTests(unittest.TestCase):
    TOOLS = {
        "node": "22",
        "protoc": "36.2",
        "zig": "0.16.0",
        "pipx:fonttools": "4.63.0",
    }

    def test_setup_node_formats_and_key_ordering(self) -> None:
        yml = """jobs:
  test:
    steps:
      - uses: actions/setup-node@sha1 # v7
        with:
          node-version: '22'
      - name: Second
        uses: actions/setup-node@sha2
        with:
          node-version: "22" # LTS
      - with:
          node-version: 22
        uses: actions/setup-node@sha3
      - name: Shell script mentioning setup-node inside run
        run: |
          cat <<'EOF'
          - uses: actions/setup-node@sha4
            with:
              node-version: '18'
          EOF
"""
        self.assertEqual(
            ci_tool_versions.check_workflow_actions(
                yml,
                rel_path=".github/workflows/example.yml",
                expected_node="22",
                mise_tools=self.TOOLS,
            ),
            [],
        )

    def test_setup_node_mismatch_and_missing_version_fail(self) -> None:
        yml = """jobs:
  test:
    steps:
      - uses: actions/setup-node@sha1
        with:
          node-version: '20'
      - uses: actions/setup-node@sha2
"""
        failures = ci_tool_versions.check_workflow_actions(
            yml,
            rel_path=".github/workflows/example.yml",
            expected_node="22",
            mise_tools=self.TOOLS,
        )
        self.assertEqual(len(failures), 2, failures)
        self.assertIn("node-version='20'", failures[0])
        self.assertIn("missing `node-version`", failures[1])

    def test_mise_action_install_args_checks(self) -> None:
        valid = """jobs:
  test:
    steps:
      - uses: jdx/mise-action@sha1
        with:
          version: 2026.11.2
          install_args: protoc zig pipx:fonttools -y
"""
        self.assertEqual(
            ci_tool_versions.check_workflow_actions(
                valid,
                rel_path=".github/workflows/example.yml",
                expected_node="22",
                mise_tools=self.TOOLS,
            ),
            [],
        )

        bad = """jobs:
  test:
    steps:
      - uses: jdx/mise-action@sha1
        with:
          version: 2026.11.2
      - uses: jdx/mise-action@sha2
        with:
          install_args: protoc@36.1 unknown-tool
"""
        failures = ci_tool_versions.check_workflow_actions(
            bad,
            rel_path=".github/workflows/example.yml",
            expected_node="22",
            mise_tools=self.TOOLS,
        )
        self.assertEqual(len(failures), 3, failures)
        self.assertIn("must set `install_args`", failures[0])
        self.assertIn("@version", failures[1])
        self.assertIn("not pinned in mise.toml", failures[2])


class RealRepoTests(unittest.TestCase):
    def test_real_repo_passes(self) -> None:
        self.assertEqual(ci_tool_versions.check_repo(), [])


if __name__ == "__main__":
    unittest.main()
