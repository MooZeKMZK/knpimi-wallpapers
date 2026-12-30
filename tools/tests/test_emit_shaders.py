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

WE_REQUIRED_UNIFORMS = (
    "u_palette_preset",
    "u_shape",
    "u_color_from",
    "u_color_to",
    "u_pixel_size",
    "u_max_dim",
    "u_orb_enabled",
    "u_orb_pos",
    "u_orb_alpha",
    "u_speed",
    "u_logo_brand",
    "u_logo_language",
    "u_logo_layout",
    "u_logo_position",
    "u_logo_scale",
    "u_logo_opacity",
    "u_logo_pixelated",
)


def _strip_comments(src: str) -> str:
    src = re.sub(r"/\*.*?\*/", "", src, flags=re.DOTALL)
    src = re.sub(r"//[^\n]*", "", src)
    return src


def _extract_uv_rects(src: str) -> list[tuple[float, float, float, float]]:
    pattern = re.compile(
        r"uvRect\s*=\s*vec4\(\s*"
        r"([0-9.]+)\s*,\s*([0-9.]+)\s*,\s*([0-9.]+)\s*,\s*([0-9.]+)\s*\)"
    )
    return [tuple(float(v) for v in m.groups()) for m in pattern.finditer(src)]


class TestEmitShaders(unittest.TestCase):
    def test_linux_gles3_shaders_compile_with_glslang(self):
        with tempfile.TemporaryDirectory() as tmp:
            linux_dir = Path(tmp) / "linux"
            we_dir = Path(tmp) / "we"
            emit_all(CORE_PATH, ATLAS_JSON, linux_dir, we_dir)

            vert = linux_dir / "swirl.vert"
            frag = linux_dir / "swirl.frag"
            self.assertTrue(vert.is_file())
            self.assertTrue(frag.is_file())

            self.assertIn("#version 300 es", vert.read_text(encoding="utf-8"))
            frag_src = frag.read_text(encoding="utf-8")
            self.assertIn("#version 300 es", frag_src)
            self.assertIn("uniform int u_shape;", frag_src)
            self.assertIn("evalBackgroundInv(", frag_src)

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
                    f"glslangValidator failed for {shader_path.name}:\n{res.stdout}\n{res.stderr}",
                )

    def test_we_shader_dialect_rules_and_gles3_shim_compile(self):
        with tempfile.TemporaryDirectory() as tmp:
            linux_dir = Path(tmp) / "linux"
            we_dir = Path(tmp) / "we"
            emit_all(CORE_PATH, ATLAS_JSON, linux_dir, we_dir)

            vert_src = (we_dir / "swirl.vert").read_text(encoding="utf-8")
            frag_src = (we_dir / "swirl.frag").read_text(encoding="utf-8")

            # Required WE built-ins & cross-platform helpers
            self.assertIn("g_Screen", frag_src)
            self.assertIn("g_Time", frag_src)
            self.assertIn("g_Texture0", frag_src)
            self.assertIn("texSample2D", frag_src)
            self.assertIn("texSample2DLod", frag_src)
            self.assertIn("frac(", frag_src)
            self.assertIn("CAST2(", frag_src)
            self.assertIn("CAST3(", frag_src)
            self.assertIn("CAST4(", frag_src)

            # All 16 WE uniforms declared with inline JSON material keys
            for key in WE_REQUIRED_UNIFORMS:
                self.assertRegex(
                    frag_src,
                    rf'uniform\s+\w+\s+{re.escape(key)}\s*;\s*//\s*\{{.*"material"\s*:\s*"{re.escape(key)}"',
                    f"Missing or malformed WE material uniform declaration for {key}",
                )

            # Strictly forbidden WE / Android GLES 3.0 constructs
            for name, src in (("swirl.vert", vert_src), ("swirl.frag", frag_src)):
                self.assertNotIn("#elif", src, f"Forbidden #elif in {name}")
                self.assertNotRegex(src, r"\bfract\s*\(", f"Forbidden fract() in {name}")
                code = _strip_comments(src)
                # No bitwise operators (&, |, ^, <<, >>) — allow logical && and ||
                self.assertNotRegex(
                    code,
                    r"(?<!&)&(?!&)|(?<!\|)\|(?!\|)|\^|<<|>>",
                    f"Forbidden bitwise operator in {name}",
                )
                # No array subscripting (static or dynamic)
                self.assertNotRegex(
                    code,
                    r"\w+\s*\[",
                    f"Forbidden array indexing in {name}",
                )

            # Compile WE shaders through glslangValidator using a GLES 3.00 WE compatibility shim
            vert_shim = (
                "#version 300 es\n"
                "precision highp float;\n"
                "#define attribute in\n"
                "#define varying out\n"
                "#define mul(v, m) ((m) * (v))\n"
            )
            frag_shim = (
                "#version 300 es\n"
                "precision highp float;\n"
                "precision highp int;\n"
                "#define varying in\n"
                "#define CAST2(x) vec2(x)\n"
                "#define CAST3(x) vec3(x)\n"
                "#define CAST4(x) vec4(x)\n"
                "#define frac(x) fract(x)\n"
                "#define texSample2D(s, uv) texture((s), (uv))\n"
                "#define texSample2DLod(s, uv, lod) textureLod((s), (uv), (lod))\n"
                "out vec4 we_fragColor;\n"
                "#define gl_FragColor we_fragColor\n"
            )
            shim_vert = Path(tmp) / "we_shim.vert"
            shim_frag = Path(tmp) / "we_shim.frag"
            shim_vert.write_text(vert_shim + vert_src, encoding="utf-8")
            shim_frag.write_text(frag_shim + frag_src, encoding="utf-8")
            for shader_path in (shim_vert, shim_frag):
                res = subprocess.run(
                    ["glslangValidator", str(shader_path)],
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(
                    res.returncode,
                    0,
                    f"WE GLES3 shim compile failed for {shader_path.name}:\n{res.stdout}\n{res.stderr}",
                )

    def test_we_shader_handles_hlsl_and_glsl_uv_orientation(self):
        with tempfile.TemporaryDirectory() as tmp:
            linux_dir = Path(tmp) / "linux"
            we_dir = Path(tmp) / "we"
            emit_all(CORE_PATH, ATLAS_JSON, linux_dir, we_dir)

            vert_src = (we_dir / "swirl.vert").read_text(encoding="utf-8")
            frag_src = (we_dir / "swirl.frag").read_text(encoding="utf-8")

            # Both HLSL and GLSL orientation guards present (Review Focus #5)
            self.assertIn("#ifdef HLSL", vert_src)
            self.assertIn("#else", vert_src)
            self.assertIn("#ifdef HLSL", frag_src)
            self.assertIn("1.0 - v_TexCoord.y", frag_src)
            # atan2 (HLSL) vs atan (GLSL) compatibility
            self.assertIn("atan2(", frag_src)
            self.assertIn("atan(", frag_src)

    def test_emitted_atlas_uv_rects_match_json(self):
        meta = json.loads(ATLAS_JSON.read_text(encoding="utf-8"))
        expected_rects = [tuple(s["uv_rect"]) for s in meta["slots"]]
        self.assertEqual(len(expected_rects), 12)

        with tempfile.TemporaryDirectory() as tmp:
            linux_dir = Path(tmp) / "linux"
            we_dir = Path(tmp) / "we"
            emit_all(CORE_PATH, ATLAS_JSON, linux_dir, we_dir)

            for label, path in (
                ("linux", linux_dir / "swirl.frag"),
                ("we", we_dir / "swirl.frag"),
            ):
                rects = _extract_uv_rects(path.read_text(encoding="utf-8"))
                self.assertEqual(
                    len(rects),
                    12,
                    f"Expected 12 emitted UV rects in {label} shader, found {len(rects)}",
                )
                for idx, (got, exp) in enumerate(zip(rects, expected_rects)):
                    for c in range(4):
                        self.assertAlmostEqual(
                            got[c],
                            exp[c],
                            delta=1e-5,
                            msg=f"{label} slot {idx} coord {c} mismatch: {got} vs {exp}",
                        )

    def test_logo_sampling_is_uniform_control_flow_and_pixelated_uses_explicit_lod(self):
        with tempfile.TemporaryDirectory() as tmp:
            linux_dir = Path(tmp) / "linux"
            we_dir = Path(tmp) / "we"
            emit_all(CORE_PATH, ATLAS_JSON, linux_dir, we_dir)

            linux_frag = (linux_dir / "swirl.frag").read_text(encoding="utf-8")
            we_frag = (we_dir / "swirl.frag").read_text(encoding="utf-8")

            self.assertIn("textureLod(u_logo_atlas", linux_frag)
            self.assertIn("texSample2DLod(g_Texture0", we_frag)

            for label, src in (("linux", linux_frag), ("we", we_frag)):
                comp_start = src.index("vec3 compositeLogo(")
                comp_body = src[comp_start : src.index("void main()", comp_start)]
                sample_idx = comp_body.index("SWIRL_SAMPLE_ATLAS(")
                lod_idx = comp_body.index("SWIRL_SAMPLE_ATLAS_LOD(")
                inside_return_idx = comp_body.index("if (!inside)")
                self.assertLess(
                    sample_idx,
                    inside_return_idx,
                    f"{label}: implicit-gradient atlas sample must precede varying !inside return",
                )
                self.assertLess(
                    lod_idx,
                    inside_return_idx,
                    f"{label}: explicit-LOD atlas sample must precede varying !inside return",
                )

    def test_we_preset_palettes_match_linux_config(self):
        config_rs = (REPO_ROOT / "linux-runner" / "src" / "config.rs").read_text(encoding="utf-8")

        def parse_rust_rgb(const_name: str) -> tuple[float, float, float]:
            m = re.search(
                rf"const\s+{re.escape(const_name)}\s*:\s*\[f32;\s*3\]\s*=\s*\[([^\]]+)\];",
                config_rs,
            )
            self.assertIsNotNone(m, f"Missing {const_name} in config.rs")
            vals = []
            for part in m.group(1).split(","):
                part = part.strip()
                if "/" in part:
                    num, den = part.split("/")
                    vals.append(float(num.strip()) / float(den.strip()))
                else:
                    vals.append(float(part))
            self.assertEqual(len(vals), 3)
            return (vals[0], vals[1], vals[2])

        with tempfile.TemporaryDirectory() as tmp:
            linux_dir = Path(tmp) / "linux"
            we_dir = Path(tmp) / "we"
            emit_all(CORE_PATH, ATLAS_JSON, linux_dir, we_dir)
            we_frag = (we_dir / "swirl.frag").read_text(encoding="utf-8")

        fn_start = we_frag.index("void resolveWePalette(")
        fn_body = we_frag[fn_start : we_frag.index("int resolveWeLogoSlot(", fn_start)]

        vec3_pat = r"vec3\(\s*([0-9.]+)\s*,\s*([0-9.]+)\s*,\s*([0-9.]+)\s*\)"
        block_checks = [
            ("if (preset == 1)", "RGB_WEBDEV_TO", "RGB_WEBDEV_FROM"),
            ("else if (preset == 2)", "RGB_DATA_AI_TO", "RGB_DATA_AI_FROM"),
            ("else if (preset == 3)", "RGB_CYBERSEC_TO", "RGB_CYBERSEC_FROM"),
            ("else if (preset == 4)", "RGB_OLED_DARK_TO", "RGB_OLED_DARK_FROM"),
            ("} else {\n        // KNPiMI default", "RGB_KNPIMI_TO", "RGB_KNPIMI_FROM"),
        ]
        for marker, rust_to, rust_from in block_checks:
            idx = fn_body.index(marker)
            snippet = fn_body[idx : idx + 220]
            to_m = re.search(rf"colTo\s*=\s*{vec3_pat};", snippet)
            from_m = re.search(rf"colFrom\s*=\s*{vec3_pat};", snippet)
            self.assertIsNotNone(to_m, f"Missing colTo for {marker}")
            self.assertIsNotNone(from_m, f"Missing colFrom for {marker}")
            we_to = tuple(float(v) for v in to_m.groups())
            we_from = tuple(float(v) for v in from_m.groups())
            exp_to = parse_rust_rgb(rust_to)
            exp_from = parse_rust_rgb(rust_from)
            for c in range(3):
                self.assertAlmostEqual(
                    we_to[c], exp_to[c], delta=1e-5, msg=f"{marker} colTo[{c}] mismatch"
                )
                self.assertAlmostEqual(
                    we_from[c], exp_from[c], delta=1e-5, msg=f"{marker} colFrom[{c}] mismatch"
                )


if __name__ == "__main__":
    unittest.main()
