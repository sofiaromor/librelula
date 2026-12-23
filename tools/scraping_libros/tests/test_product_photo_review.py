import sys
import unittest
from pathlib import Path

from PIL import Image, ImageDraw

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
from revisar_fotos_producto import has_light_background, needs_crop, prepared_isbns


class ProductPhotoReviewTest(unittest.TestCase):
    def test_book_photographed_on_white_is_detected(self):
        photo = Image.new("RGB", (552, 690), "white")
        ImageDraw.Draw(photo).polygon([(104, 80), (412, 52), (412, 634), (104, 602)], fill="#8C3E13")
        self.assertTrue(has_light_background(photo))

    def test_flat_cover_is_not_detected(self):
        self.assertFalse(has_light_background(Image.new("RGB", (400, 600), "#8C3E13")))
        self.assertFalse(has_light_background(Image.new("RGB", (400, 600), "#FBE7C6")))

    def test_verified_isbns_are_skipped(self):
        prepared = prepared_isbns()
        for isbn in ("9791387901813", "9791388147272"):
            self.assertIn(isbn, prepared)
            self.assertFalse(needs_crop({"isbn": isbn, "cover": "https://example.test/x.jpg"}, prepared))


if __name__ == "__main__":
    unittest.main()
