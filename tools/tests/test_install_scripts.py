import re
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
INSTALL_PS1 = REPO_ROOT / "install.ps1"
TEST_INSTALL_PS1 = REPO_ROOT / "tools" / "tests" / "test_install_ps1.ps1"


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


if __name__ == "__main__":
    unittest.main()
