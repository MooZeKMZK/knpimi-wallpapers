import json
import sys
import tempfile
import unittest
from pathlib import Path
from PIL import Image

REPO_ROOT = Path(__file__).resolve().parents[2]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from tools.build_atlas import build_atlas


class TestBuildAtlas(unittest.TestCase):
    def test_atlas_dimensions_gutters_rgb_and_metadata(self):
        with tempfile.TemporaryDirectory() as tmp:
            out_png = Path(tmp) / "logo_atlas.png"
            out_json = Path(tmp) / "atlas_layout.json"
            meta = build_atlas(REPO_ROOT / "assets" / "logos", out_png, out_json)

            self.assertEqual(meta["atlas_size"], [2048, 2048])
            self.assertEqual(meta["gutter_px"], 4)
            self.assertEqual([s["index"] for s in meta["slots"]], list(range(12)))

            # Verify JSON written to disk matches returned dict
            disk_meta = json.loads(out_json.read_text(encoding="utf-8"))
            self.assertEqual(disk_meta, meta)

            expected_order = [
                ("knpimi", "sygnet"),
                ("webdev", "sygnet"),
                ("data_ai", "sygnet"),
                ("cybersec", "sygnet"),
                ("knpimi", "horizontal_pl"),
                ("webdev", "horizontal_pl"),
                ("data_ai", "horizontal_pl"),
                ("cybersec", "horizontal_pl"),
                ("knpimi", "horizontal_en"),
                ("webdev", "horizontal_en"),
                ("data_ai", "horizontal_en"),
                ("cybersec", "horizontal_en"),
            ]
            self.assertEqual(
                [(s["brand"], s["variant"]) for s in meta["slots"]],
                expected_order,
            )

            img = Image.open(out_png)
            self.assertEqual(img.size, (2048, 2048))
            self.assertEqual(img.mode, "RGBA")

            alpha = img.getchannel("A")
            # Verify RGB is pure white (255, 255, 255) on all non-zero alpha
            # and (0, 0, 0) where alpha == 0.
            r_ch, g_ch, b_ch, a_ch = img.split()
            r_bytes = r_ch.tobytes()
            g_bytes = g_ch.tobytes()
            b_bytes = b_ch.tobytes()
            a_bytes = a_ch.tobytes()
            for r, g, b, a in zip(r_bytes, g_bytes, b_bytes, a_bytes):
                if a > 0:
                    self.assertEqual((r, g, b), (255, 255, 255))
                else:
                    self.assertEqual((r, g, b), (0, 0, 0))

            for slot in meta["slots"]:
                u0, v0, u1, v1 = slot["uv_rect"]
                self.assertTrue(0.0 < u0 < u1 < 1.0)
                self.assertTrue(0.0 < v0 < v1 < 1.0)
                x0, y0 = round(u0 * 2048), round(v0 * 2048)
                x1, y1 = round(u1 * 2048), round(v1 * 2048)
                self.assertIsNotNone(alpha.crop((x0, y0, x1, y1)).getbbox())
                self.assertLess(
                    abs((x1 - x0) / (y1 - y0) - slot["aspect"]) / slot["aspect"],
                    0.015,
                )
                if slot["variant"] == "sygnet":
                    self.assertLess(abs(slot["aspect"] - 1.0), 0.02)
                else:
                    self.assertTrue(3.0 <= slot["aspect"] <= 4.0)
                # Verify 4px transparent gutter on all 4 sides of the active slot
                for g in range(1, 5):
                    for bx in range(max(0, x0 - g), min(2048, x1 + g)):
                        if y0 - g >= 0:
                            self.assertEqual(alpha.getpixel((bx, y0 - g)), 0)
                        if y1 - 1 + g < 2048:
                            self.assertEqual(alpha.getpixel((bx, y1 - 1 + g)), 0)
                    for by in range(max(0, y0 - g), min(2048, y1 + g)):
                        if x0 - g >= 0:
                            self.assertEqual(alpha.getpixel((x0 - g, by)), 0)
                        if x1 - 1 + g < 2048:
                            self.assertEqual(alpha.getpixel((x1 - 1 + g, by)), 0)

    def test_missing_source_logo_raises(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaises(FileNotFoundError):
                build_atlas(Path(tmp), Path(tmp) / "a.png", Path(tmp) / "a.json")


if __name__ == "__main__":
    unittest.main()
