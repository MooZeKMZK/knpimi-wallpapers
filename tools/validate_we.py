#!/usr/bin/env python3
"""Static validator for the KNPiMI Universal Dithered Swirl Wallpaper Engine Scene."""

from __future__ import annotations

import argparse
import json
import math
import re
import sys
from pathlib import Path
from typing import Any

REQUIRED_PROPERTIES: dict[str, dict[str, Any]] = {
    "palette_preset": {
        "type": "combo",
        "default": "knpimi",
        "options": ["knpimi", "webdev", "data_ai", "cybersec", "oled_dark", "custom"],
    },
    "shape": {
        "type": "combo",
        "default": "swirl",
        "options": ["swirl", "spiral", "warped", "moire", "metaballs", "aurora"],
    },
    "color_from": {
        "type": "color",
        "default": "0.6235 0.3922 0.6510",
        "condition_substrings": ["palette_preset", "custom"],
    },
    "color_to": {
        "type": "color",
        "default": "0.1804 0.3922 0.6824",
        "condition_substrings": ["palette_preset", "custom"],
    },
    "logo_brand": {
        "type": "combo",
        "default": "auto",
        "options": ["auto", "knpimi", "webdev", "data_ai", "cybersec", "none"],
    },
    "logo_language": {
        "type": "combo",
        "default": "pl",
        "options": ["pl", "en"],
    },
    "logo_layout": {
        "type": "combo",
        "default": "auto",
        "options": ["auto", "horizontal", "sygnet"],
    },
    "logo_position": {
        "type": "combo",
        "default": "center",
        "options": ["center", "bottom_right", "bottom_left", "top_right", "top_left"],
    },
    "logo_scale": {
        "type": "slider",
        "default": 0.38,
        "min": 0.15,
        "max": 0.75,
    },
    "logo_opacity": {
        "type": "slider",
        "default": 1.0,
        "min": 0.1,
        "max": 1.0,
    },
    "logo_pixelated": {
        "type": "bool",
        "default": False,
    },
    "pixel_size": {
        "type": "slider",
        "default": 4,
        "min": 1,
        "max": 12,
    },
    "max_dim": {
        "type": "slider",
        "default": 640,
        "min": 160,
        "max": 1080,
    },
    "orb_enabled": {
        "type": "bool",
        "default": True,
    },
    "speed": {
        "type": "slider",
        "default": 1.0,
        "min": 0.25,
        "max": 2.0,
    },
}

VALID_PROP_TYPES = {"combo", "color", "slider", "bool", "text", "file"}
PNG_MAGIC = b"\x89PNG\r\n\x1a\n"

_BLOCK_COMMENT_RE = re.compile(r"/\*.*?\*/", re.DOTALL)
_LINE_COMMENT_RE = re.compile(r"//[^\n]*")
_UNIFORM_META_RE = re.compile(
    r"^\s*uniform\s+\w+\s+(\w+)\s*;\s*//\s*(\{.*\})\s*$", re.MULTILINE
)


def _strip_comments(code: str) -> str:
    code = _BLOCK_COMMENT_RE.sub("", code)
    return _LINE_COMMENT_RE.sub("", code)


def _is_number(val: Any) -> bool:
    return isinstance(val, (int, float)) and not isinstance(val, bool) and math.isfinite(val)


def _validate_we_rgb_string(val: Any, context: str, errors: list[str]) -> None:
    if not isinstance(val, str):
        errors.append(f"{context}: expected WE normalized 'r g b' string, got {type(val).__name__}")
        return
    stripped = val.strip()
    if stripped.startswith("#"):
        errors.append(
            f"{context}: hex color '{stripped}' is invalid in Wallpaper Engine; "
            "use normalized 'r g b' floats in [0, 1]"
        )
        return
    parts = stripped.split()
    if len(parts) != 3:
        errors.append(
            f"{context}: WE color '{val}' must have exactly 3 space-separated floats in [0, 1]"
        )
        return
    for idx, part in enumerate(parts):
        try:
            comp = float(part)
        except ValueError:
            errors.append(f"{context}: color component {idx} ('{part}') is not a float")
            return
        if not math.isfinite(comp) or comp < 0.0 or comp > 1.0:
            errors.append(
                f"{context}: color component {idx} ({comp}) must be within [0.0, 1.0]"
            )


def _load_json(path: Path, label: str, errors: list[str]) -> dict[str, Any] | None:
    if not path.is_file():
        errors.append(f"Missing required file: {label} ({path})")
        return None
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        errors.append(f"Invalid JSON in {label}: {exc}")
        return None
    if not isinstance(data, dict):
        errors.append(f"{label}: root JSON value must be an object")
        return None
    return data


def _extract_shader_material_keys(
    shader_text: str, shader_label: str, errors: list[str]
) -> set[str]:
    keys: set[str] = set()
    for match in _UNIFORM_META_RE.finditer(shader_text):
        uniform_name, raw_json = match.group(1), match.group(2)
        try:
            meta = json.loads(raw_json)
        except json.JSONDecodeError as exc:
            errors.append(
                f"{shader_label}: invalid inline JSON comment on uniform '{uniform_name}': {exc}"
            )
            continue
        if not isinstance(meta, dict):
            errors.append(
                f"{shader_label}: inline metadata for uniform '{uniform_name}' must be a JSON object"
            )
            continue
        mat_key = meta.get("material")
        if isinstance(mat_key, str) and mat_key.strip():
            keys.add(mat_key.strip())
        if meta.get("type") == "color" and "default" in meta:
            _validate_we_rgb_string(
                meta["default"], f"{shader_label} uniform '{uniform_name}' default", errors
            )
    return keys


def _validate_shader_dialect(
    vert_path: Path, frag_path: Path, errors: list[str]
) -> set[str]:
    declared_keys: set[str] = set()
    combined_code_parts: list[str] = []

    for path, role in ((vert_path, "vertex"), (frag_path, "fragment")):
        if not path.is_file():
            errors.append(f"Missing {role} shader: {path}")
            continue
        text = path.read_text(encoding="utf-8")
        declared_keys |= _extract_shader_material_keys(text, path.name, errors)
        code = _strip_comments(text)
        combined_code_parts.append(code)

        if re.search(r"^\s*#\s*elif\b", code, re.MULTILINE):
            errors.append(
                f"{path.name}: '#elif' is forbidden in Wallpaper Engine Android GLES 3.0 shaders"
            )
        if re.search(r"\bfract\s*\(", code):
            errors.append(
                f"{path.name}: 'fract(' is forbidden in Wallpaper Engine shaders; use 'frac('"
            )
        if re.search(r"(?<!&)&(?!&)|(?<!\|)\|(?!\|)|<<|>>|\^|~", code):
            errors.append(
                f"{path.name}: bitwise operators are forbidden in Wallpaper Engine shaders"
            )
        if re.search(r"\[\s*[A-Za-z_]", code):
            errors.append(
                f"{path.name}: dynamic array indexing is forbidden in Android GLES 3.0 shaders"
            )

        if role == "fragment":
            for required_token in ("g_Screen", "g_Time", "texSample2D", "frac(", "CAST3("):
                if required_token not in code:
                    errors.append(
                        f"{path.name}: missing required Wallpaper Engine token '{required_token}'"
                    )

    combined = "\n".join(combined_code_parts)
    if combined and "HLSL" not in combined:
        errors.append(
            "Wallpaper Engine shaders must guard DX11 HLSL vs GLES3 orientation/builtins with HLSL #ifdef/#ifndef"
        )

    return declared_keys


def _validate_project_json(
    we_dir: Path, require_preview: bool, errors: list[str]
) -> tuple[dict[str, Any] | None, dict[str, Any]]:
    project = _load_json(we_dir / "project.json", "project.json", errors)
    if project is None:
        return None, {}

    if project.get("type") != "scene":
        errors.append(f"project.json: 'type' must be 'scene', got {project.get('type')!r}")

    scene_file = project.get("file")
    if not isinstance(scene_file, str) or not scene_file.strip():
        errors.append("project.json: 'file' must be a non-empty string")
    elif not (we_dir / scene_file).is_file():
        errors.append(f"project.json: referenced scene file '{scene_file}' does not exist")

    if not isinstance(project.get("title"), str) or not project["title"].strip():
        errors.append("project.json: 'title' must be a non-empty string")

    preview = project.get("preview")
    if not isinstance(preview, str) or not preview.strip():
        errors.append("project.json: 'preview' must be a non-empty string")
    else:
        preview_path = we_dir / preview
        if preview_path.exists():
            if not preview_path.is_file() or preview_path.stat().st_size == 0:
                errors.append(f"project.json: preview file '{preview}' is empty or not a regular file")
        elif require_preview:
            errors.append(f"project.json: required preview file '{preview}' is missing")

    general = project.get("general")
    if not isinstance(general, dict):
        errors.append("project.json: 'general' must be an object")
        return project, {}

    props = general.get("properties")
    if not isinstance(props, dict):
        errors.append("project.json: 'general.properties' must be an object")
        return project, {}

    # Validate every declared property structurally
    for name, prop in props.items():
        ctx = f"project.json general.properties.{name}"
        if not isinstance(prop, dict):
            errors.append(f"{ctx}: property definition must be an object")
            continue
        ptype = prop.get("type")
        if ptype not in VALID_PROP_TYPES:
            errors.append(f"{ctx}: unsupported property type {ptype!r}")
            continue
        if not isinstance(prop.get("text"), str) or not prop["text"].strip():
            errors.append(f"{ctx}: missing non-empty 'text' label")
        if "value" not in prop:
            errors.append(f"{ctx}: missing 'value'")
            continue

        val = prop["value"]
        if ptype == "color":
            _validate_we_rgb_string(val, ctx, errors)
        elif ptype == "combo":
            opts = prop.get("options")
            if not isinstance(opts, list) or not opts:
                errors.append(f"{ctx}: combo property must have a non-empty 'options' list")
            else:
                opt_vals = []
                for idx, opt in enumerate(opts):
                    if (
                        not isinstance(opt, dict)
                        or not isinstance(opt.get("label"), str)
                        or "value" not in opt
                    ):
                        errors.append(f"{ctx}.options[{idx}]: must have 'label' and 'value'")
                    else:
                        opt_vals.append(opt["value"])
                if val not in opt_vals:
                    errors.append(f"{ctx}: default value {val!r} is not in options {opt_vals!r}")
        elif ptype == "slider":
            pmin, pmax = prop.get("min"), prop.get("max")
            if not (_is_number(pmin) and _is_number(pmax) and _is_number(val)):
                errors.append(f"{ctx}: slider requires finite numeric 'min', 'max', and 'value'")
            elif not (pmin <= val <= pmax):
                errors.append(f"{ctx}: slider default {val} outside [{pmin}, {pmax}]")
        elif ptype == "bool":
            if not isinstance(val, bool):
                errors.append(f"{ctx}: bool property 'value' must be boolean, got {val!r}")

    # Validate the 15 required spec properties & defaults
    for name, spec in REQUIRED_PROPERTIES.items():
        if name not in props:
            errors.append(f"project.json: missing required user property '{name}'")
            continue
        prop = props[name]
        if not isinstance(prop, dict):
            continue
        ctx = f"project.json general.properties.{name}"
        if prop.get("type") != spec["type"]:
            errors.append(f"{ctx}: expected type '{spec['type']}', got {prop.get('type')!r}")
            continue

        if spec["type"] == "combo":
            opt_vals = [
                opt.get("value")
                for opt in prop.get("options", [])
                if isinstance(opt, dict)
            ]
            if opt_vals != spec["options"]:
                errors.append(f"{ctx}: expected option values {spec['options']!r}, got {opt_vals!r}")
            if prop.get("value") != spec["default"]:
                errors.append(f"{ctx}: expected default {spec['default']!r}, got {prop.get('value')!r}")
        elif spec["type"] == "color":
            if prop.get("value") != spec["default"]:
                errors.append(f"{ctx}: expected default {spec['default']!r}, got {prop.get('value')!r}")
            cond = prop.get("condition", "")
            for substr in spec.get("condition_substrings", []):
                if not isinstance(cond, str) or substr not in cond:
                    errors.append(f"{ctx}: 'condition' must reference {substr!r}")
        elif spec["type"] == "slider":
            if _is_number(prop.get("min")) and not math.isclose(prop["min"], spec["min"], abs_tol=1e-6):
                errors.append(f"{ctx}: expected min {spec['min']}, got {prop['min']}")
            if _is_number(prop.get("max")) and not math.isclose(prop["max"], spec["max"], abs_tol=1e-6):
                errors.append(f"{ctx}: expected max {spec['max']}, got {prop['max']}")
            if _is_number(prop.get("value")) and not math.isclose(prop["value"], spec["default"], abs_tol=1e-6):
                errors.append(f"{ctx}: expected default {spec['default']}, got {prop['value']}")
        elif spec["type"] == "bool":
            if prop.get("value") is not spec["default"]:
                errors.append(f"{ctx}: expected default {spec['default']!r}, got {prop.get('value')!r}")

    return project, props


def _validate_texture_ref(we_dir: Path, tex_ref: str, ctx: str, errors: list[str]) -> None:
    if not isinstance(tex_ref, str) or not tex_ref.strip():
        errors.append(f"{ctx}: texture path must be a non-empty string")
        return
    candidates = [we_dir / tex_ref]
    if not Path(tex_ref).suffix:
        candidates.extend([we_dir / f"{tex_ref}.png", we_dir / f"{tex_ref}.tex"])
    found = next((p for p in candidates if p.is_file()), None)
    if found is None:
        errors.append(f"{ctx}: texture '{tex_ref}' not found on disk")
        return
    if found.stat().st_size == 0:
        errors.append(f"{ctx}: texture '{tex_ref}' is empty")
        return
    if found.suffix.lower() == ".png":
        header = found.read_bytes()[:8]
        if header != PNG_MAGIC:
            errors.append(f"{ctx}: texture '{tex_ref}' does not have a valid PNG header")


def _validate_orb_scripts(orb_scripts: dict[str, str], errors: list[str]) -> None:
    if not orb_scripts:
        errors.append("scene.json: missing SceneScript for pointer/touch orb smoothing and fade-out")
        return
    combined = "\n".join(orb_scripts.values())
    if "engine.frametime" not in combined:
        errors.append("scene.json orb SceneScript: must use 'engine.frametime' for frame-rate-independent smoothing")
    if not re.search(r"0\.1\b", combined):
        errors.append("scene.json orb SceneScript: must clamp dt <= 0.1 to survive suspend/resume spikes")
    if "Math.exp" not in combined:
        errors.append("scene.json orb SceneScript: must use exponential smoothing (Math.exp)")
    if not re.search(r"\b1\.5\b", combined):
        errors.append("scene.json orb SceneScript: must implement 1.5s stillness fade-out")

    # Guard against calling input/engine screen globals outside functions (WE runtime error)
    for key, script in orb_scripts.items():
        first_fn = re.search(r"\bexport\s+function\b", script)
        if first_fn is None:
            errors.append(f"scene.json {key} SceneScript: missing 'export function'")
            continue
        preamble = script[: first_fn.start()]
        for forbidden_top in ("input.cursorScreenPosition", "engine.screenResolution", "engine.frametime"):
            if forbidden_top in preamble:
                errors.append(
                    f"scene.json {key} SceneScript: '{forbidden_top}' must not be read at module top level"
                )


def _iter_csv_blocks(obj: dict[str, Any]) -> list[tuple[str, dict[str, Any]]]:
    blocks: list[tuple[str, dict[str, Any]]] = []
    if isinstance(obj.get("constantshadervalues"), dict):
        blocks.append(("object.constantshadervalues", obj["constantshadervalues"]))
    for e_idx, effect in enumerate(obj.get("effects", []) or []):
        if not isinstance(effect, dict):
            continue
        for p_idx, eff_pass in enumerate(effect.get("passes", []) or []):
            if isinstance(eff_pass, dict) and isinstance(eff_pass.get("constantshadervalues"), dict):
                blocks.append(
                    (f"effects[{e_idx}].passes[{p_idx}].constantshadervalues", eff_pass["constantshadervalues"])
                )
    return blocks


def validate_we_project(we_dir: Path, *, require_preview: bool = False) -> list[str]:
    """Validate a Wallpaper Engine Scene directory and return a list of error strings."""
    we_dir = Path(we_dir)
    errors: list[str] = []

    if not we_dir.is_dir():
        return [f"Wallpaper Engine directory does not exist: {we_dir}"]

    project, props = _validate_project_json(we_dir, require_preview, errors)
    if project is None:
        return errors

    scene_file = project.get("file")
    if not isinstance(scene_file, str) or not scene_file.strip():
        return errors
    scene = _load_json(we_dir / scene_file, scene_file, errors)
    if scene is None:
        return errors

    general = scene.get("general")
    if not isinstance(general, dict):
        errors.append(f"{scene_file}: 'general' must be an object")
    else:
        ortho = general.get("orthogonalprojection")
        if not isinstance(ortho, dict) or not (
            _is_number(ortho.get("width"))
            and ortho["width"] > 0
            and _is_number(ortho.get("height"))
            and ortho["height"] > 0
        ):
            errors.append(
                f"{scene_file}: 'general.orthogonalprojection' must define positive width and height"
            )
        if "clearcolor" in general:
            _validate_we_rgb_string(general["clearcolor"], f"{scene_file} general.clearcolor", errors)

    objects = scene.get("objects")
    if not isinstance(objects, list) or not objects:
        errors.append(f"{scene_file}: 'objects' must be a non-empty array")
        return errors

    bound_users: set[str] = set()
    scene_bound_shader_keys: set[str] = set()
    shader_declared_keys: set[str] = set()
    orb_scripts: dict[str, str] = {}
    has_fullscreen_layer = False

    for idx, obj in enumerate(objects):
        ctx = f"{scene_file} objects[{idx}]"
        if not isinstance(obj, dict):
            errors.append(f"{ctx}: object entry must be a JSON object")
            continue

        model_ref = obj.get("image")
        if isinstance(model_ref, str) and model_ref.strip():
            has_fullscreen_layer = True
            model = _load_json(we_dir / model_ref, model_ref, errors)
            if model is not None:
                mat_ref = model.get("material")
                if not isinstance(mat_ref, str) or not mat_ref.strip():
                    errors.append(f"{model_ref}: missing 'material' reference")
                else:
                    material = _load_json(we_dir / mat_ref, mat_ref, errors)
                    if material is not None:
                        passes = material.get("passes")
                        if not isinstance(passes, list) or not passes:
                            errors.append(f"{mat_ref}: 'passes' must be a non-empty array")
                        else:
                            for p_idx, mat_pass in enumerate(passes):
                                p_ctx = f"{mat_ref} passes[{p_idx}]"
                                if not isinstance(mat_pass, dict):
                                    errors.append(f"{p_ctx}: pass must be an object")
                                    continue
                                shader_name = mat_pass.get("shader")
                                if not isinstance(shader_name, str) or not shader_name.strip():
                                    errors.append(f"{p_ctx}: missing 'shader' name")
                                else:
                                    shader_base = (
                                        we_dir / shader_name
                                        if shader_name.startswith("shaders/")
                                        else we_dir / "shaders" / shader_name
                                    )
                                    pass_keys = _validate_shader_dialect(
                                        shader_base.with_suffix(".vert"),
                                        shader_base.with_suffix(".frag"),
                                        errors,
                                    )
                                    shader_declared_keys |= pass_keys

                                    mat_csv = mat_pass.get("constantshadervalues", {})
                                    if isinstance(mat_csv, dict):
                                        for mkey, mval in mat_csv.items():
                                            if isinstance(mval, str) and mval.strip().startswith("#"):
                                                errors.append(
                                                    f"{p_ctx} constantshadervalues.{mkey}: "
                                                    "hex color is invalid in Wallpaper Engine"
                                                )
                                            if pass_keys and mkey not in pass_keys:
                                                errors.append(
                                                    f"{p_ctx} constantshadervalues.{mkey}: "
                                                    f"not declared in shader '{shader_name}'"
                                                )

                                textures = mat_pass.get("textures")
                                if not isinstance(textures, list) or not textures:
                                    errors.append(f"{p_ctx}: must bind at least one texture (logo atlas)")
                                else:
                                    for t_idx, tex_ref in enumerate(textures):
                                        _validate_texture_ref(
                                            we_dir, tex_ref, f"{p_ctx} textures[{t_idx}]", errors
                                        )

        for block_name, csv in _iter_csv_blocks(obj):
            for key, binding in csv.items():
                scene_bound_shader_keys.add(key)
                b_ctx = f"{ctx} {block_name}.{key}"
                if isinstance(binding, str) and binding.strip().startswith("#"):
                    errors.append(f"{b_ctx}: hex color is invalid in Wallpaper Engine")
                elif isinstance(binding, dict):
                    if "user" in binding:
                        raw_user = binding["user"]
                        if isinstance(raw_user, str):
                            user_key = raw_user
                        elif isinstance(raw_user, dict) and isinstance(raw_user.get("name"), str):
                            user_key = raw_user["name"]
                        else:
                            errors.append(f"{b_ctx}: invalid 'user' binding format {raw_user!r}")
                            user_key = None

                        if user_key is not None:
                            if user_key not in props:
                                errors.append(
                                    f"{b_ctx}: references unknown project.json user property '{user_key}'"
                                )
                            else:
                                bound_users.add(user_key)
                                if props[user_key].get("type") == "color" and "value" in binding:
                                    _validate_we_rgb_string(binding["value"], f"{b_ctx}.value", errors)

                    if "script" in binding:
                        script = binding["script"]
                        if not isinstance(script, str) or not script.strip():
                            errors.append(f"{b_ctx}: 'script' must be a non-empty string")
                        elif "orb" in key:
                            orb_scripts[key] = script

    if not has_fullscreen_layer:
        errors.append(f"{scene_file}: must contain a fullscreen image layer object")

    for req_prop in REQUIRED_PROPERTIES:
        if req_prop in props and req_prop not in bound_users:
            errors.append(
                f"{scene_file}: project.json user property '{req_prop}' is not bound in constantshadervalues"
            )

    if shader_declared_keys:
        for key in sorted(scene_bound_shader_keys - shader_declared_keys):
            errors.append(
                f"{scene_file}: constantshadervalues key '{key}' is not declared by shader metadata"
            )
        for key in sorted(shader_declared_keys - scene_bound_shader_keys):
            errors.append(
                f"{scene_file}: shader material uniform '{key}' is not bound in constantshadervalues"
            )

    _validate_orb_scripts(orb_scripts, errors)

    return errors


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Validate a Wallpaper Engine Scene directory for KNPiMI Dithered Swirl."
    )
    parser.add_argument("we_dir", type=Path, help="Path to the Wallpaper Engine scene directory")
    parser.add_argument(
        "--require-preview",
        action="store_true",
        help="Require preview.jpg to exist on disk",
    )
    args = parser.parse_args(argv)

    errors = validate_we_project(args.we_dir, require_preview=args.require_preview)
    if errors:
        for err in errors:
            print(f"ERROR: {err}", file=sys.stderr)
        print(f"Validation failed with {len(errors)} error(s).", file=sys.stderr)
        return 1

    print(f"OK: {args.we_dir} passed validation (0 errors).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
