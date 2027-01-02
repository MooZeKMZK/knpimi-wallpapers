import re
import unittest
from pathlib import Path

try:
    import yaml
except ImportError:  # pragma: no cover - optional in minimal Python environments
    yaml = None

REPO_ROOT = Path(__file__).resolve().parents[2]
README_PATH = REPO_ROOT / "README.md"
INSTALL_PS1 = REPO_ROOT / "install.ps1"
TEST_INSTALL_PS1 = REPO_ROOT / "tools" / "tests" / "test_install_ps1.ps1"
RELEASE_WORKFLOW = REPO_ROOT / ".github" / "workflows" / "release.yml"
CI_WORKFLOW = REPO_ROOT / ".github" / "workflows" / "ci.yml"


def _extract_job_block(workflow_text: str, job_name: str) -> str:
    lines = workflow_text.splitlines()
    in_jobs = False
    in_target = False
    block: list[str] = []
    for line in lines:
        if not in_jobs:
            if line == "jobs:":
                in_jobs = True
            continue
        if re.match(r"^\S", line):
            break
        if re.match(rf"^  {re.escape(job_name)}:\s*$", line):
            in_target = True
            continue
        if in_target:
            if re.match(r"^  [A-Za-z0-9_-]+:\s*$", line):
                break
            block.append(line)
    return "\n".join(block)


def _load_job_steps(path: Path, job_name: str) -> list[dict]:
    text = path.read_text(encoding="utf-8")
    if yaml is not None:
        data = yaml.safe_load(text)
        return data["jobs"][job_name]["steps"]

    job_block = _extract_job_block(text, job_name)
    steps: list[dict] = []
    current_lines: list[str] = []
    in_steps = False
    for line in job_block.splitlines():
        if re.match(r"^    steps:\s*$", line):
            in_steps = True
            continue
        if not in_steps:
            continue
        if re.match(r"^    \S", line):
            break
        if re.match(r"^      - ", line):
            if current_lines:
                steps.append({"_raw": "\n".join(current_lines)})
            current_lines = [line]
        elif current_lines:
            current_lines.append(line)
    if current_lines:
        steps.append({"_raw": "\n".join(current_lines)})
    return steps


def _step_text(step: dict) -> str:
    if "_raw" in step:
        return step["_raw"]
    parts = [str(step.get("name", "")), str(step.get("uses", "")), str(step.get("run", ""))]
    with_block = step.get("with")
    if isinstance(with_block, dict):
        parts.extend(str(v) for v in with_block.values())
    return "\n".join(parts)


class TestInstallPs1Contracts(unittest.TestCase):
    def test_install_ps1_exists_and_uses_ps51_safe_syntax(self):
        self.assertTrue(INSTALL_PS1.is_file(), f"Missing installer script: {INSTALL_PS1}")
        content = INSTALL_PS1.read_text(encoding="utf-8")

        self.assertIn("SecurityProtocolType]::Tls12", content)
        self.assertIn("Set-StrictMode -Version Latest", content)
        self.assertIn("-UseBasicParsing", content)
        self.assertIn("-as [type]", content)

        # Ensure no PowerShell 7-only operators or parameters.
        self.assertNotIn("??=", content)
        self.assertNotIn("??", content)
        self.assertNotIn("-SkipHttpErrorCheck", content)

        # Ensure here-strings are properly closed and never nested (PS 5.1/7+ lexer rule).
        in_here = None
        for lineno, line in enumerate(content.splitlines(), start=1):
            if in_here is None:
                if line.rstrip().endswith("@'"):
                    in_here = "'@"
                elif line.rstrip().endswith('@"'):
                    in_here = '"@'
            else:
                if line == in_here:
                    in_here = None
                elif line.rstrip().endswith("@'") or line.rstrip().endswith('@"'):
                    self.fail(f"Nested here-string detected at line {lineno} in install.ps1: {line!r}")
        self.assertIsNone(in_here, f"Unclosed here-string expecting {in_here!r} in install.ps1")

    def test_install_ps1_matches_windows_daemon_contracts(self):
        self.assertTrue(INSTALL_PS1.is_file(), f"Missing installer script: {INSTALL_PS1}")
        content = INSTALL_PS1.read_text(encoding="utf-8")

        expected_params = [
            "$Version",
            "$InstallDir",
            "$BinaryPath",
            "$NoStart",
            "$NoAutostart",
            "$NoPath",
            "$NoShortcut",
            "$NoUninstallEntry",
            "$Uninstall",
            "$Purge",
        ]
        for param in expected_params:
            self.assertRegex(
                content,
                re.escape(param) + r"\b",
                f"Missing parameter {param} in install.ps1",
            )

        required_literals = [
            "SwirlWallpaperControlClass",
            "WM_CLOSE",
            "0x0010",
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            "SwirlWallpaper",
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall\SwirlWallpaper",
            "DoNotExpandEnvironmentNames",
            "WM_SETTINGCHANGE",
            "0x001A",
            "SHA256SUMS.txt",
            "Get-FileHash",
            "SHA256",
            "SWIRL_RELEASE_BASE_URL",
            "Swirl Wallpaper.lnk",
            "uninstall.ps1",
            "Set-Location",
        ]
        for literal in required_literals:
            self.assertIn(literal, content, f"Missing contract token {literal!r} in install.ps1")

        # Never call the GitHub REST API (avoid rate limits).
        self.assertNotIn("api.github.com", content)

        # FindWindowW must pass [NullString]::Value (not $null, which coerces to "" in PowerShell).
        self.assertRegex(content, r"FindWindowW\([^)]*\[NullString\]::Value\)")
        self.assertNotRegex(content, r"FindWindowW\([^)]*\$null\b")

        # Generated uninstall.ps1 must use UTF-8 with BOM for Windows PowerShell 5.1 non-ASCII paths.
        self.assertIn("UTF8Encoding($true)", content)
        self.assertNotIn("UTF8Encoding($false)", content)

        # Keep daemon-stop and PATH logic single-sourced and emitted into uninstall.ps1.
        self.assertIn("function Update-SwirlPathString", content)
        self.assertIn("Function:\\$fnName", content)
        self.assertEqual(content.count("FindWindowW("), 2)
        self.assertEqual(content.count("DoNotExpandEnvironmentNames"), 1)
        self.assertEqual(content.count("WM_SETTINGCHANGE"), 2)
        self.assertEqual(content.count("Update-SwirlPathString -PathValue"), 2)

    def test_install_ps1_test_runner_exists(self):
        self.assertTrue(TEST_INSTALL_PS1.is_file(), f"Missing Windows test runner: {TEST_INSTALL_PS1}")
        content = TEST_INSTALL_PS1.read_text(encoding="utf-8")

        self.assertIn("ParseFile", content)
        self.assertTrue(
            "Invoke-Expression" in content or "[scriptblock]::Create" in content,
            "test_install_ps1.ps1 must test in-memory execution",
        )
        self.assertIn("DoNotExpandEnvironmentNames", content)
        self.assertIn("ExpandString", content)
        self.assertIn("Swirl Test Dir", content)
        self.assertIn("mismatch", content.lower())
        self.assertIn("../evil", content)
        self.assertIn("uninstall.ps1", content)
        # Ensure repeated-session install is exercised (at least two invocations with -BinaryPath).
        self.assertGreaterEqual(
            content.count("-BinaryPath $BinaryPath"),
            2,
            "test_install_ps1.ps1 must exercise repeated-session install",
        )
        # Hashtable.Values shadows a 'Values' key; snapshot must use 'Entries'.
        self.assertNotIn("$Snapshot.Values", content)
        self.assertIn("$Snapshot.Entries", content)


class TestWorkflowContracts(unittest.TestCase):
    def test_release_workflow_attaches_install_scripts_and_hashes_them(self):
        self.assertTrue(RELEASE_WORKFLOW.is_file(), f"Missing release workflow: {RELEASE_WORKFLOW}")
        steps = _load_job_steps(RELEASE_WORKFLOW, "release")
        self.assertGreater(len(steps), 0, "release job must define steps")

        checkout_idx = next(
            (i for i, s in enumerate(steps) if "actions/checkout@" in _step_text(s)),
            None,
        )
        download_idx = next(
            (i for i, s in enumerate(steps) if "actions/download-artifact@" in _step_text(s)),
            None,
        )
        self.assertIsNotNone(checkout_idx, "release job must checkout repository so install scripts exist")
        self.assertIsNotNone(download_idx, "release job must download build artifacts")
        self.assertLess(
            checkout_idx,
            download_idx,
            "release job must run actions/checkout BEFORE actions/download-artifact so checkout does not wipe dist/",
        )

        stage_idx = next(
            (
                i
                for i, s in enumerate(steps)
                if "dist/install.sh" in _step_text(s)
                and "dist/install.ps1" in _step_text(s)
                and "action-gh-release" not in _step_text(s)
            ),
            None,
        )
        self.assertIsNotNone(stage_idx, "release job must stage install.sh and install.ps1 into dist/")
        self.assertGreater(stage_idx, download_idx, "install scripts must be staged after download-artifact")

        sha_idx = next(
            (i for i, s in enumerate(steps) if "SHA256SUMS.txt" in _step_text(s) and "sha256sum" in _step_text(s)),
            None,
        )
        self.assertIsNotNone(sha_idx, "release job must generate SHA256SUMS.txt")
        self.assertGreater(sha_idx, stage_idx, "SHA256SUMS.txt must be generated after staging install scripts")
        sha_text = _step_text(steps[sha_idx])
        for asset in ("install.sh", "install.ps1"):
            self.assertRegex(
                sha_text,
                rf"sha256sum[^\n]*\b{re.escape(asset)}\b",
                f"SHA256SUMS.txt command must include {asset}",
            )
            self.assertRegex(
                sha_text,
                rf"test -f[^\n]*\b{re.escape(asset)}\b",
                f"Generate SHA256SUMS.txt step must verify {asset} exists",
            )

        gh_release_steps = [s for s in steps if "softprops/action-gh-release@v2" in _step_text(s)]
        self.assertEqual(len(gh_release_steps), 1, "Expected one softprops/action-gh-release@v2 step")
        release_text = _step_text(gh_release_steps[0])
        self.assertIn("dist/install.sh", release_text)
        self.assertIn("dist/install.ps1", release_text)
        self.assertIn("dist/SHA256SUMS.txt", release_text)

    def test_ci_workflow_verifies_linux_and_windows_install_scripts(self):
        self.assertTrue(CI_WORKFLOW.is_file(), f"Missing CI workflow: {CI_WORKFLOW}")

        linux_steps = _load_job_steps(CI_WORKFLOW, "linux")
        self.assertTrue(
            any("bash -n install.sh" in _step_text(s) for s in linux_steps),
            "linux CI job must validate install.sh with 'bash -n install.sh'",
        )

        windows_steps = _load_job_steps(CI_WORKFLOW, "windows")
        build_idx = next(
            (i for i, s in enumerate(windows_steps) if "cargo build --release -p swirl-windows" in _step_text(s)),
            None,
        )
        ps_test_idx = next(
            (
                i
                for i, s in enumerate(windows_steps)
                if "powershell.exe" in _step_text(s) and "tools/tests/test_install_ps1.ps1" in _step_text(s)
            ),
            None,
        )
        self.assertIsNotNone(build_idx, "windows CI job must build swirl-windows release binary")
        self.assertIsNotNone(
            ps_test_idx,
            "windows CI job must run tools/tests/test_install_ps1.ps1 with powershell.exe",
        )
        self.assertGreater(ps_test_idx, build_idx, "install.ps1 test must run after release binary build")
        ps_test_text = _step_text(windows_steps[ps_test_idx])
        self.assertIn("-BinaryPath target/release/swirl-wallpaper-win.exe", ps_test_text)
        self.assertIn("-ExecutionPolicy Bypass", ps_test_text)


class TestReadmeInstallDocs(unittest.TestCase):
    def test_readme_documents_linux_and_windows_one_liners_and_uninstall(self):
        self.assertTrue(README_PATH.is_file(), f"Missing README.md: {README_PATH}")
        content = README_PATH.read_text(encoding="utf-8")

        required_strings = [
            "curl -fsSL https://github.com/MooZeKMZK/knpimi-wallpapers/releases/latest/download/install.sh | bash",
            "curl -fsSL https://github.com/MooZeKMZK/knpimi-wallpapers/releases/latest/download/install.sh | bash -s -- --uninstall",
            "irm https://github.com/MooZeKMZK/knpimi-wallpapers/releases/latest/download/install.ps1 | iex",
            r"%LOCALAPPDATA%\Programs\swirl-wallpaper",
            r"%APPDATA%\swirl-wallpaper\config.toml",
            r'& "$env:LOCALAPPDATA\Programs\swirl-wallpaper\uninstall.ps1"',
            "Installed Apps",
            "uninstall.ps1",
            "--uninstall",
            r".\install.ps1 -BinaryPath target\release\swirl-wallpaper-win.exe",
        ]
        for expected in required_strings:
            self.assertIn(expected, content, f"README.md missing {expected!r}")

        layout_match = re.search(
            r"^## Repository Layout & Verification\s*\n+```text\n(?P<tree>.*?)\n```",
            content,
            flags=re.MULTILINE | re.DOTALL,
        )
        self.assertIsNotNone(layout_match, "README.md must keep the Repository Layout code block")
        self.assertIn("install.ps1", layout_match.group("tree"))
        self.assertIn("install.sh", layout_match.group("tree"))

        windows_match = re.search(
            r"^### Windows \(`x86_64`\)\s*\n(?P<section>.*?)(?=^### |\Z)",
            content,
            flags=re.MULTILINE | re.DOTALL,
        )
        self.assertIsNotNone(windows_match, "README.md must keep the Windows install section")
        win_section = windows_match.group("section")
        self.assertIn(r"preserves any existing `%APPDATA%\swirl-wallpaper\config.toml`", win_section)
        self.assertIn(r"preserves `%APPDATA%\swirl-wallpaper\config.toml`", win_section)


if __name__ == "__main__":
    unittest.main()
