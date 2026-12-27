#!/usr/bin/env python3
"""Deterministic 2048x2048 monochrome white logo texture atlas builder."""

from __future__ import annotations

import argparse
import json
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from PIL import Image

ATLAS_SIZE = 2048
GUTTER_PX = 4


@dataclass(frozen=True)
class SlotSpec:
    index: int
    brand: str
    variant: str
    filename: str
    cell: tuple[int, int, int, int]  # (x0, y0, x1, y1)


SLOT_SPECS: tuple[SlotSpec, ...] = (
    # Row 0 (y: 0..512): 4 sygnets at 512x512 each (504x504 inner)
    SlotSpec(0, "knpimi", "sygnet", "knpimi_sygnet.png", (0, 0, 512, 512)),
    SlotSpec(1, "webdev", "sygnet", "webdev_sygnet.png", (512, 0, 1024, 512)),
    SlotSpec(2, "data_ai", "sygnet", "data_ai_sygnet.png", (1024, 0, 1536, 512)),
    SlotSpec(3, "cybersec", "sygnet", "cybersec_sygnet.png", (1536, 0, 2048, 512)),
    # Rows 1..4 left column (x: 0..1024): 4 PL horizontal logos at 1024x384 (1016x376 inner)
    SlotSpec(4, "knpimi", "horizontal_pl", "knpimi_pl.png", (0, 512, 1024, 896)),
    SlotSpec(5, "webdev", "horizontal_pl", "webdev_pl.png", (0, 896, 1024, 1280)),
    SlotSpec(6, "data_ai", "horizontal_pl", "data_ai_pl.png", (0, 1280, 1024, 1664)),
    SlotSpec(7, "cybersec", "horizontal_pl", "cybersec_pl.png", (0, 1664, 1024, 2048)),
    # Rows 1..4 right column (x: 1024..2048): 4 EN horizontal logos at 1024x384 (1016x376 inner)
    SlotSpec(8, "knpimi", "horizontal_en", "knpimi_en.png", (1024, 512, 2048, 896)),
    SlotSpec(9, "webdev", "horizontal_en", "webdev_en.png", (1024, 896, 2048, 1280)),
    SlotSpec(10, "data_ai", "horizontal_en", "data_ai_en.png", (1024, 1280, 2048, 1664)),
    SlotSpec(11, "cybersec", "horizontal_en", "cybersec_en.png", (1024, 1664, 2048, 2048)),
)


def build_atlas(logos_dir: Path, out_png: Path, out_json: Path) -> dict[str, Any]:
    """Pack the 12 monochrome white logos into a 2048x2048 RGBA PNG atlas and JSON metadata."""
    logos_dir = Path(logos_dir)
    out_png = Path(out_png)
    out_json = Path(out_json)

    atlas = Image.new("RGBA", (ATLAS_SIZE, ATLAS_SIZE), (0, 0, 0, 0))
    slots_meta: list[dict[str, Any]] = []

    for spec in SLOT_SPECS:
        src_path = logos_dir / spec.filename
        if not src_path.is_file():
            raise FileNotFoundError(f"Missing required logo source: {src_path}")

        with Image.open(src_path) as raw_img:
            rgba = raw_img.convert("RGBA")
            src_w, src_h = rgba.size
            if src_w <= 0 or src_h <= 0:
                raise ValueError(f"Invalid logo dimensions for {src_path}: {rgba.size}")

            cx0, cy0, cx1, cy1 = spec.cell
            inner_w = (cx1 - cx0) - 2 * GUTTER_PX
            inner_h = (cy1 - cy0) - 2 * GUTTER_PX

            scale = min(inner_w / src_w, inner_h / src_h)
            target_w = max(1, min(inner_w, round(src_w * scale)))
            target_h = max(1, min(inner_h, round(src_h * scale)))

            alpha = rgba.getchannel("A").resize(
                (target_w, target_h), Image.Resampling.LANCZOS
            )
            if alpha.getbbox() is None:
                raise ValueError(f"Logo alpha channel is empty: {src_path}")

            white_ch = alpha.point(lambda a: 255 if a > 0 else 0)
            tile = Image.merge("RGBA", (white_ch, white_ch, white_ch, alpha))

            px = cx0 + GUTTER_PX + (inner_w - target_w) // 2
            py = cy0 + GUTTER_PX + (inner_h - target_h) // 2
            atlas.paste(tile, (px, py))

            uv_rect = [
                px / ATLAS_SIZE,
                py / ATLAS_SIZE,
                (px + target_w) / ATLAS_SIZE,
                (py + target_h) / ATLAS_SIZE,
            ]
            slots_meta.append(
                {
                    "index": spec.index,
                    "brand": spec.brand,
                    "variant": spec.variant,
                    "uv_rect": uv_rect,
                    "aspect": target_w / target_h,
                }
            )

    meta: dict[str, Any] = {
        "atlas_size": [ATLAS_SIZE, ATLAS_SIZE],
        "gutter_px": GUTTER_PX,
        "slots": slots_meta,
    }

    out_png.parent.mkdir(parents=True, exist_ok=True)
    out_json.parent.mkdir(parents=True, exist_ok=True)
    atlas.save(out_png, format="PNG", optimize=True)
    out_json.write_text(json.dumps(meta, indent=2) + "\n", encoding="utf-8")
    return meta


def main() -> None:
    repo_root = Path(__file__).resolve().parents[1]
    parser = argparse.ArgumentParser(description="Build 2048x2048 monochrome white logo atlas.")
    parser.add_argument(
        "--logos-dir",
        type=Path,
        default=repo_root / "assets" / "logos",
        help="Directory containing the 12 source monochrome white PNGs.",
    )
    parser.add_argument(
        "--out-png",
        type=Path,
        default=repo_root / "assets" / "logo_atlas.png",
        help="Destination path for the 2048x2048 PNG atlas.",
    )
    parser.add_argument(
        "--out-json",
        type=Path,
        default=repo_root / "shaders" / "atlas_layout.json",
        help="Destination path for atlas UV/aspect JSON metadata.",
    )
    args = parser.parse_args()
    build_atlas(args.logos_dir, args.out_png, args.out_json)


if __name__ == "__main__":
    main()
