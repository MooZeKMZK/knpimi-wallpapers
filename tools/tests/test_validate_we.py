import json
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from tools.validate_we import validate_we_project

WE_DIR = REPO_ROOT / "wallpaper-engine"

EXPECTED_PROPERTIES = (
    "palette_preset",
    "shape",
    "color_from",
    "color_to",
    "logo_brand",
    "logo_language",
    "logo_layout",
    "logo_position",
    "logo_scale",
    "logo_opacity",
    "logo_pixelated",
    "pixel_size",
    "max_dim",
    "orb_enabled",
    "speed",
)


class TestValidateWe(unittest.TestCase):
    def _clone_valid_project(self, tmp: Path) -> Path:
        dest = tmp / "we"
        shutil.copytree(WE_DIR, dest)
        # Ensure self-contained fixture if shaders/atlas are tested in isolation
        shaders_dir = dest / "shaders"
        shaders_dir.mkdir(parents=True, exist_ok=True)
        vert = shaders_dir / "swirl.vert"
        frag = shaders_dir / "swirl.frag"
        if not vert.exists():
            vert.write_text(
                "uniform mat4 g_ModelViewProjectionMatrix;\n"
                "attribute vec3 a_Position;\n"
                "attribute vec2 a_TexCoord;\n"
                "varying vec2 v_TexCoord;\n"
                "void main() {\n"
                "  gl_Position = mul(vec4(a_Position, 1.0), g_ModelViewProjectionMatrix);\n"
                "  v_TexCoord = a_TexCoord;\n"
                "}\n",
                encoding="utf-8",
            )
        if not frag.exists():
            frag.write_text(
                "uniform vec4 g_Screen;\n"
                "uniform float g_Time;\n"
                "uniform sampler2D g_Texture0;\n"
                "uniform float u_palette_preset; // {\"material\":\"u_palette_preset\",\"default\":0}\n"
                "uniform float u_shape; // {\"material\":\"u_shape\",\"default\":0}\n"
                "uniform vec3 u_color_from; // {\"material\":\"u_color_from\",\"default\":\"0.6235 0.3922 0.6510\"}\n"
                "uniform vec3 u_color_to; // {\"material\":\"u_color_to\",\"default\":\"0.1804 0.3922 0.6824\"}\n"
                "uniform float u_pixel_size; // {\"material\":\"u_pixel_size\",\"default\":4}\n"
                "uniform float u_max_dim; // {\"material\":\"u_max_dim\",\"default\":640}\n"
                "uniform float u_orb_enabled; // {\"material\":\"u_orb_enabled\",\"default\":1}\n"
                "uniform vec2 u_orb_pos; // {\"material\":\"u_orb_pos\",\"default\":\"0.5 0.5\"}\n"
                "uniform float u_orb_alpha; // {\"material\":\"u_orb_alpha\",\"default\":0}\n"
                "uniform float u_speed; // {\"material\":\"u_speed\",\"default\":1}\n"
                "uniform float u_logo_brand; // {\"material\":\"u_logo_brand\",\"default\":0}\n"
                "uniform float u_logo_language; // {\"material\":\"u_logo_language\",\"default\":0}\n"
                "uniform float u_logo_layout; // {\"material\":\"u_logo_layout\",\"default\":0}\n"
                "uniform float u_logo_position; // {\"material\":\"u_logo_position\",\"default\":0}\n"
                "uniform float u_logo_scale; // {\"material\":\"u_logo_scale\",\"default\":0.38}\n"
                "uniform float u_logo_opacity; // {\"material\":\"u_logo_opacity\",\"default\":1.0}\n"
                "uniform float u_logo_pixelated; // {\"material\":\"u_logo_pixelated\",\"default\":0}\n"
                "varying vec2 v_TexCoord;\n"
                "void main() {\n"
                "#ifdef HLSL\n"
                "  vec2 uv = v_TexCoord;\n"
                "#else\n"
                "  vec2 uv = vec2(v_TexCoord.x, 1.0 - v_TexCoord.y);\n"
                "#endif\n"
                "  float f = frac(g_Time * u_speed + g_Screen.x * 0.0);\n"
                "  vec4 tex = texSample2D(g_Texture0, uv);\n"
                "  gl_FragColor = vec4(CAST3(f) + tex.rgb, 1.0);\n"
                "}\n",
                encoding="utf-8",
            )
        atlas = dest / "materials" / "logo_atlas.png"
        if not atlas.exists():
            atlas.parent.mkdir(parents=True, exist_ok=True)
            atlas.write_bytes(b"\x89PNG\r\n\x1a\n" + b"\x00" * 32)
        return dest

    def test_valid_we_project_passes(self):
        errors = validate_we_project(WE_DIR)
        self.assertEqual(errors, [], f"Expected 0 errors, got: {errors}")

    def test_project_json_properties_and_defaults(self):
        project_path = WE_DIR / "project.json"
        self.assertTrue(project_path.is_file(), "wallpaper-engine/project.json missing")
        project = json.loads(project_path.read_text(encoding="utf-8"))

        self.assertEqual(project.get("type"), "scene")
        self.assertEqual(project.get("file"), "scene.json")
        self.assertEqual(project.get("preview"), "preview.jpg")

        props = project.get("general", {}).get("properties", {})
        self.assertEqual(set(props.keys()), set(EXPECTED_PROPERTIES))

        # Palette preset & WE normalized RGB colors (Review Focus #5)
        self.assertEqual(props["palette_preset"]["type"], "combo")
        self.assertEqual(props["palette_preset"]["value"], "knpimi")
        preset_vals = [opt["value"] for opt in props["palette_preset"]["options"]]
        self.assertEqual(
            preset_vals,
            ["knpimi", "webdev", "data_ai", "cybersec", "oled_dark", "custom"],
        )

        self.assertEqual(props["shape"]["type"], "combo")
        self.assertEqual(props["shape"]["value"], "swirl")
        shape_vals = [opt["value"] for opt in props["shape"]["options"]]
        self.assertEqual(
            shape_vals,
            ["swirl", "spiral", "warped", "moire", "metaballs", "aurora"],
        )

        self.assertEqual(props["color_from"]["type"], "color")
        self.assertEqual(props["color_from"]["value"], "0.6235 0.3922 0.6510")
        self.assertIn("custom", props["color_from"].get("condition", ""))

        self.assertEqual(props["color_to"]["type"], "color")
        self.assertEqual(props["color_to"]["value"], "0.1804 0.3922 0.6824")
        self.assertIn("custom", props["color_to"].get("condition", ""))

        # Logo properties & defaults
        self.assertEqual(props["logo_brand"]["type"], "combo")
        self.assertEqual(props["logo_brand"]["value"], "auto")
        brand_vals = [opt["value"] for opt in props["logo_brand"]["options"]]
        self.assertEqual(
            brand_vals,
            ["auto", "knpimi", "webdev", "data_ai", "cybersec", "none"],
        )

        self.assertEqual(props["logo_language"]["type"], "combo")
        self.assertEqual(props["logo_language"]["value"], "pl")
        self.assertEqual(
            [opt["value"] for opt in props["logo_language"]["options"]],
            ["pl", "en"],
        )

        self.assertEqual(props["logo_layout"]["type"], "combo")
        self.assertEqual(props["logo_layout"]["value"], "auto")
        self.assertEqual(
            [opt["value"] for opt in props["logo_layout"]["options"]],
            ["auto", "horizontal", "sygnet"],
        )

        self.assertEqual(props["logo_position"]["type"], "combo")
        self.assertEqual(props["logo_position"]["value"], "center")
        self.assertEqual(
            [opt["value"] for opt in props["logo_position"]["options"]],
            ["center", "bottom_right", "bottom_left", "top_right", "top_left"],
        )

        self.assertEqual(props["logo_scale"]["type"], "slider")
        self.assertAlmostEqual(props["logo_scale"]["value"], 0.38)
        self.assertAlmostEqual(props["logo_scale"]["min"], 0.15)
        self.assertAlmostEqual(props["logo_scale"]["max"], 0.75)

        self.assertEqual(props["logo_opacity"]["type"], "slider")
        self.assertAlmostEqual(props["logo_opacity"]["value"], 1.0)
        self.assertAlmostEqual(props["logo_opacity"]["min"], 0.1)
        self.assertAlmostEqual(props["logo_opacity"]["max"], 1.0)

        self.assertEqual(props["logo_pixelated"]["type"], "bool")
        self.assertIs(props["logo_pixelated"]["value"], False)

        # Swirl properties & defaults
        self.assertEqual(props["pixel_size"]["type"], "slider")
        self.assertEqual(props["pixel_size"]["value"], 4)
        self.assertEqual(props["pixel_size"]["min"], 1)
        self.assertEqual(props["pixel_size"]["max"], 12)

        self.assertEqual(props["max_dim"]["type"], "slider")
        self.assertEqual(props["max_dim"]["value"], 640)
        self.assertEqual(props["max_dim"]["min"], 160)
        self.assertEqual(props["max_dim"]["max"], 1080)

        self.assertEqual(props["orb_enabled"]["type"], "bool")
        self.assertIs(props["orb_enabled"]["value"], True)

        self.assertEqual(props["speed"]["type"], "slider")
        self.assertAlmostEqual(props["speed"]["value"], 1.0)
        self.assertAlmostEqual(props["speed"]["min"], 0.25)
        self.assertAlmostEqual(props["speed"]["max"], 2.0)

    def test_scene_bindings_and_textures_exist(self):
        project = json.loads((WE_DIR / "project.json").read_text(encoding="utf-8"))
        scene = json.loads((WE_DIR / "scene.json").read_text(encoding="utf-8"))
        props = project["general"]["properties"]

        ortho = scene.get("general", {}).get("orthogonalprojection", {})
        self.assertGreater(ortho.get("width", 0), 0)
        self.assertGreater(ortho.get("height", 0), 0)

        objects = scene.get("objects", [])
        self.assertTrue(objects, "scene.json must define at least one object")

        bound_users = set()
        orb_scripts = []
        for obj in objects:
            model_rel = obj.get("image")
            self.assertTrue(model_rel, "fullscreen object must reference model JSON")
            model_path = WE_DIR / model_rel
            self.assertTrue(model_path.is_file(), f"Missing model: {model_path}")
            model = json.loads(model_path.read_text(encoding="utf-8"))

            mat_path = WE_DIR / model["material"]
            self.assertTrue(mat_path.is_file(), f"Missing material: {mat_path}")
            material = json.loads(mat_path.read_text(encoding="utf-8"))

            for p in material.get("passes", []):
                shader_name = p["shader"]
                shader_base = (
                    WE_DIR / shader_name
                    if shader_name.startswith("shaders/")
                    else WE_DIR / "shaders" / shader_name
                )
                self.assertTrue(shader_base.with_suffix(".vert").is_file())
                self.assertTrue(shader_base.with_suffix(".frag").is_file())
                for tex in p.get("textures", []):
                    self.assertTrue((WE_DIR / tex).is_file(), f"Missing texture: {tex}")

            csv = obj.get("constantshadervalues", {})
            for key, binding in csv.items():
                if isinstance(binding, dict):
                    if "user" in binding:
                        user_ref = (
                            binding["user"]["name"]
                            if isinstance(binding["user"], dict)
                            else binding["user"]
                        )
                        self.assertIn(user_ref, props)
                        bound_users.add(user_ref)
                    if "script" in binding and "orb" in key:
                        orb_scripts.append(binding["script"])

        self.assertEqual(bound_users, set(EXPECTED_PROPERTIES))
        combined_orb_script = "\n".join(orb_scripts)
        self.assertIn("engine.frametime", combined_orb_script)
        self.assertIn("0.1", combined_orb_script)
        self.assertIn("Math.exp", combined_orb_script)
        self.assertIn("1.5", combined_orb_script)

    def test_validator_catches_broken_color_hex_and_bad_binding(self):
        # 1. Hex color in project.json (invalid in WE; must be normalized "r g b")
        with tempfile.TemporaryDirectory() as tmp:
            we = self._clone_valid_project(Path(tmp))
            self.assertEqual(validate_we_project(we), [])

            proj_path = we / "project.json"
            proj = json.loads(proj_path.read_text(encoding="utf-8"))
            proj["general"]["properties"]["color_from"]["value"] = "#9f64a6"
            proj_path.write_text(json.dumps(proj), encoding="utf-8")

            errors = validate_we_project(we)
            self.assertTrue(
                any("color_from" in e for e in errors),
                f"Expected color_from hex error, got: {errors}",
            )

        # 2. Out-of-range RGB component in color_to
        with tempfile.TemporaryDirectory() as tmp:
            we = self._clone_valid_project(Path(tmp))
            proj_path = we / "project.json"
            proj = json.loads(proj_path.read_text(encoding="utf-8"))
            proj["general"]["properties"]["color_to"]["value"] = "1.2 0.3 0.4"
            proj_path.write_text(json.dumps(proj), encoding="utf-8")

            errors = validate_we_project(we)
            self.assertTrue(
                any("color_to" in e for e in errors),
                f"Expected color_to range error, got: {errors}",
            )

        # 3. Dangling user binding in scene.json
        with tempfile.TemporaryDirectory() as tmp:
            we = self._clone_valid_project(Path(tmp))
            scene_path = we / "scene.json"
            scene = json.loads(scene_path.read_text(encoding="utf-8"))
            scene["objects"][0]["constantshadervalues"]["u_speed"]["user"] = "does_not_exist"
            scene_path.write_text(json.dumps(scene), encoding="utf-8")

            errors = validate_we_project(we)
            self.assertTrue(
                any("does_not_exist" in e for e in errors),
                f"Expected dangling user binding error, got: {errors}",
            )

        # 4. Unknown shader material key in scene.json not declared by swirl.frag
        with tempfile.TemporaryDirectory() as tmp:
            we = self._clone_valid_project(Path(tmp))
            scene_path = we / "scene.json"
            scene = json.loads(scene_path.read_text(encoding="utf-8"))
            scene["objects"][0]["constantshadervalues"]["u_nonexistent_key"] = 1.0
            scene_path.write_text(json.dumps(scene), encoding="utf-8")

            errors = validate_we_project(we)
            self.assertTrue(
                any("u_nonexistent_key" in e for e in errors),
                f"Expected unknown shader key error, got: {errors}",
            )

        # 5. Forbidden WE shader constructs (#elif, fract(, bitwise &)
        with tempfile.TemporaryDirectory() as tmp:
            we = self._clone_valid_project(Path(tmp))
            frag_path = we / "shaders" / "swirl.frag"
            original = frag_path.read_text(encoding="utf-8")
            frag_path.write_text(
                original + "\n#elif 1\nfloat bad = fract(1.0);\nint bits = 3 & 1;\n",
                encoding="utf-8",
            )

            errors = validate_we_project(we)
            self.assertTrue(any("#elif" in e for e in errors), errors)
            self.assertTrue(any("fract" in e for e in errors), errors)
            self.assertTrue(any("bitwise" in e.lower() for e in errors), errors)

        # 6. Missing texture file
        with tempfile.TemporaryDirectory() as tmp:
            we = self._clone_valid_project(Path(tmp))
            (we / "materials" / "logo_atlas.png").unlink()

            errors = validate_we_project(we)
            self.assertTrue(
                any("logo_atlas" in e for e in errors),
                f"Expected missing texture error, got: {errors}",
            )

        # 7. Missing dt clamp / 1.5s fade-out in orb SceneScript
        with tempfile.TemporaryDirectory() as tmp:
            we = self._clone_valid_project(Path(tmp))
            scene_path = we / "scene.json"
            scene = json.loads(scene_path.read_text(encoding="utf-8"))
            scene["objects"][0]["constantshadervalues"]["u_orb_pos"]["script"] = (
                "export function update(v) { return v; }"
            )
            scene["objects"][0]["constantshadervalues"]["u_orb_alpha"]["script"] = (
                "export function update() { return 0; }"
            )
            scene_path.write_text(json.dumps(scene), encoding="utf-8")

            errors = validate_we_project(we)
            self.assertTrue(
                any("SceneScript" in e or "frametime" in e for e in errors),
                f"Expected SceneScript validation error, got: {errors}",
            )

        # 8. require_preview flag checks preview.jpg presence
        with tempfile.TemporaryDirectory() as tmp:
            we = self._clone_valid_project(Path(tmp))
            preview = we / "preview.jpg"
            if preview.exists():
                preview.unlink()
            errors = validate_we_project(we, require_preview=True)
            self.assertTrue(any("preview.jpg" in e for e in errors), errors)
            preview.write_bytes(b"\xff\xd8\xff\xe0" + b"\x00" * 16)
            self.assertEqual(validate_we_project(we, require_preview=True), [])

    def test_atlas_matches_canonical_asset_and_uniform_keys_exact(self):
        canonical_atlas = REPO_ROOT / "assets" / "logo_atlas.png"
        we_atlas = WE_DIR / "materials" / "logo_atlas.png"
        self.assertTrue(canonical_atlas.is_file(), "Canonical assets/logo_atlas.png missing")
        self.assertTrue(we_atlas.is_file(), "wallpaper-engine/materials/logo_atlas.png missing")
        self.assertEqual(we_atlas.read_bytes(), canonical_atlas.read_bytes())

        frag_text = (WE_DIR / "shaders" / "swirl.frag").read_text(encoding="utf-8")
        shader_keys = set()
        for match in re.finditer(
            r"^\s*uniform\s+\w+\s+\w+\s*;\s*//\s*(\{.*\})\s*$",
            frag_text,
            re.MULTILINE,
        ):
            meta = json.loads(match.group(1))
            if "material" in meta:
                shader_keys.add(meta["material"])

        scene = json.loads((WE_DIR / "scene.json").read_text(encoding="utf-8"))
        material = json.loads((WE_DIR / "materials" / "swirl.json").read_text(encoding="utf-8"))

        scene_keys = set(scene["objects"][0]["constantshadervalues"].keys())
        mat_keys = set(material["passes"][0]["constantshadervalues"].keys())
        self.assertEqual(len(shader_keys), 17)
        self.assertEqual(scene_keys, shader_keys)
        self.assertEqual(mat_keys, shader_keys)

    def test_cli_entrypoint_passes_and_fails(self):
        script = REPO_ROOT / "tools" / "validate_we.py"
        ok_proc = subprocess.run(
            [sys.executable, str(script), str(WE_DIR)],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(ok_proc.returncode, 0, ok_proc.stderr)
        self.assertIn("0 errors", ok_proc.stdout)

        with tempfile.TemporaryDirectory() as tmp:
            bad_proc = subprocess.run(
                [sys.executable, str(script), tmp],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(bad_proc.returncode, 0)
            self.assertIn("ERROR:", bad_proc.stderr)


if __name__ == "__main__":
    unittest.main()
