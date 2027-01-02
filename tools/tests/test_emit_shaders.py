import json
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from tools.emit_shaders import emit_all

CORE_PATH = REPO_ROOT / "shaders" / "swirl_core.glsl"
ATLAS_JSON = REPO_ROOT / "shaders" / "atlas_layout.json"


def _extract_uv_rects(src: str) -> list[tuple[float, float, float, float]]:
    pattern = re.compile(
        r"uvRect\s*=\s*vec4\(\s*"
        r"([0-9.]+)\s*,\s*([0-9.]+)\s*,\s*([0-9.]+)\s*,\s*([0-9.]+)\s*\)"
    )
    return [tuple(float(v) for v in m.groups()) for m in pattern.finditer(src)]


class TestEmitShaders(unittest.TestCase):
    def test_gles300_and_gl330_shaders_compile_with_glslang(self):
        with tempfile.TemporaryDirectory() as tmp:
            gles_dir = Path(tmp) / "gles300"
            gl330_dir = Path(tmp) / "gl330"
            emit_all(CORE_PATH, ATLAS_JSON, gles_dir, gl330_dir)

            for profile, directory, header in (
                ("gles300", gles_dir, "#version 300 es"),
                ("gl330", gl330_dir, "#version 330 core"),
            ):
                vert = directory / "swirl.vert"
                frag = directory / "swirl.frag"
                self.assertTrue(vert.is_file(), f"Missing {vert}")
                self.assertTrue(frag.is_file(), f"Missing {frag}")
                vert_src = vert.read_text(encoding="utf-8")
                frag_src = frag.read_text(encoding="utf-8")
                self.assertIn(header, vert_src)
                self.assertIn(header, frag_src)
                self.assertIn("uniform int u_shape;", frag_src)
                self.assertIn("evalBackgroundInv(", frag_src)
                if profile == "gl330":
                    self.assertNotIn("precision highp", vert_src)
                    self.assertNotIn("precision highp", frag_src)
                else:
                    self.assertIn("precision highp float;", vert_src)
                    self.assertIn("precision highp float;", frag_src)
                    self.assertIn("precision highp int;", frag_src)
                for shader_path in (vert, frag):
                    res = subprocess.run(
                        ["glslangValidator", str(shader_path)],
                        capture_output=True,
                        text=True,
                        check=False,
                    )
                    self.assertEqual(
                        res.returncode,
                        0,
                        f"{profile} {shader_path.name}: {res.stdout}\n{res.stderr}",
                    )

    def test_no_residual_we_tokens_and_identical_atlas_rects(self):
        meta = json.loads(ATLAS_JSON.read_text(encoding="utf-8"))
        expected_rects = [tuple(s["uv_rect"]) for s in meta["slots"]]
        self.assertEqual(len(expected_rects), 12)
        with tempfile.TemporaryDirectory() as tmp:
            gles_dir, gl330_dir = Path(tmp) / "gles300", Path(tmp) / "gl330"
            emit_all(CORE_PATH, ATLAS_JSON, gles_dir, gl330_dir)
            for label, frag_path in (
                ("gles300", gles_dir / "swirl.frag"),
                ("gl330", gl330_dir / "swirl.frag"),
            ):
                src = frag_path.read_text(encoding="utf-8")
                for forbidden_pattern, label_tok in (
                    (r"\bg_Screen\b", "g_Screen"),
                    (r"\bg_Time\b", "g_Time"),
                    (r"\btexSample2D\b", "texSample2D"),
                    (r"\bCAST2\(", "CAST2("),
                    (r"\bCAST3\(", "CAST3("),
                    (r"\bCAST4\(", "CAST4("),
                ):
                    self.assertNotRegex(
                        src,
                        forbidden_pattern,
                        f"{label} leaked WE token {label_tok}",
                    )
                rects = _extract_uv_rects(src)
                self.assertEqual(len(rects), 12)
                for got, exp in zip(rects, expected_rects):
                    for c in range(4):
                        self.assertAlmostEqual(got[c], exp[c], delta=1e-5)

    def test_uniform_control_flow_logo_sampling_both_profiles(self):
        with tempfile.TemporaryDirectory() as tmp:
            gles_dir, gl330_dir = Path(tmp) / "gles300", Path(tmp) / "gl330"
            emit_all(CORE_PATH, ATLAS_JSON, gles_dir, gl330_dir)
            for frag_path in (gles_dir / "swirl.frag", gl330_dir / "swirl.frag"):
                src = frag_path.read_text(encoding="utf-8")
                comp = src[src.index("vec3 compositeLogo(") : src.index("void main()")]
                self.assertLess(
                    comp.index("SWIRL_SAMPLE_ATLAS("), comp.index("if (!inside)")
                )
                self.assertLess(
                    comp.index("SWIRL_SAMPLE_ATLAS_LOD("), comp.index("if (!inside)")
                )


if __name__ == "__main__":
    unittest.main()
