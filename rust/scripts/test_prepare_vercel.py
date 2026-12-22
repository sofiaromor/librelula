"""Synthetic packaging fixtures only; no provider calls or account files."""
import os
import hashlib
from pathlib import Path
import tempfile
import unittest
from unittest import mock
from prepare_vercel import prepare


class PackagingTests(unittest.TestCase):
    def test_only_allowlisted_sources_and_public_assets_are_staged(self):
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as directory:
            root = Path(directory).resolve()
            fixtures = {
                "Cargo.toml": '[dependencies]\nlibrelula-web = { path = "rust" }\n',
                "Cargo.lock": "# test lock\n",
                "api/catalog.rs": "// test handler\n",
                "vercel.json": (Path(__file__).resolve().parents[2] / "vercel.json").read_text(encoding="utf-8"),
                "rust/Cargo.toml": "# test library\n",
                "rust/src/lib.rs": "// test library\n",
                "rust/src/main.rs": "// test binary\n",
                "rust/src/original_catalog.rs": "// test catalog\n",
                "rust/src/session.rs": "// test session\n",
                "rust/src/library_writes.rs": "// test writes\n",
                "rust/src/reviews.rs": "// test reviews\n",
                "rust/src/review_read.rs": "// test review read\n",
                "rust/src/clubs.rs": "// test clubs\n",
                "rust/src/clubs_hub.rs": "// test clubs hub\n",
                "rust/src/club_detail.rs": "// test club detail\n",
                "rust/src/club_writes.rs": "// test club writes\n",
                "rust/src/club_admin.rs": "// test club admin\n",
                "rust/src/club_readings.rs": "// test club readings\n",
                "rust/src/home.rs": "// test home\n",
                "rust/src/social.rs": "// test social\n",
                "rust/src/profile.rs": "// test profile\n",
                "rust/src/collections.rs": "// test collections\n",
                "rust/src/notebook.rs": "// test notebook\n",
                "rust/src/explore.rs": "// test explore\n",
                "rust/src/editor.rs": "// test editor\n",
                "rust/src/reader.rs": "// test reader\n",
                "rust/src/ui.rs": "// test ui\n",
                "rust/static/app.css": "/* test */\n",
                "images/icon.png": "test image bytes",
                "rust/.local/test-dist/index.html": "test landing",
                "rust/.local/test-dist/assets/main.js": 'const route = "/api/catalog/books";',
                "rust/.env": "SYNTHETIC_TEST_FIXTURE_NOT_A_SECRET",
                "rust/target/private.exe": "test excluded binary",
            }
            for name, body in fixtures.items():
                path = root / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(body.encode())
            output = root / "rust/.local/test-stage"
            build = root / "rust/.local/test-dist"
            allowlist = [
                {"path": public, "sha256": hashlib.sha256(fixtures[source].encode()).hexdigest()}
                for public, source in [
                    ("index.html", "rust/.local/test-dist/index.html"),
                    ("assets/main.js", "rust/.local/test-dist/assets/main.js"),
                    ("images/icon.png", "images/icon.png"),
                ]
            ]
            (build / "assets/unreviewed.js").write_text("not in manifest")
            (root / "images/unreviewed.png").write_text("not in manifest")
            manifest = prepare(root, build, output, allowlist)
            self.assertTrue((output / "api/catalog.rs").is_file())
            self.assertTrue((output / "public/images/icon.png").is_file())
            self.assertFalse(any(output.rglob("unreviewed.*")))
            self.assertFalse(any(path.name.startswith(".env") or path.suffix == ".exe" for path in output.rglob("*")))
            self.assertIn('path = "rust"', (output / "Cargo.toml").read_text(encoding="utf-8"))
            self.assertEqual(manifest["vercel_config"]["outputDirectory"], "public")
            self.assertEqual(manifest["vercel_config"]["regions"], ["dub1"])
            rewrites = {rule["source"]: rule["destination"] for rule in manifest["vercel_config"]["rewrites"]}
            self.assertEqual(rewrites, {
                "/api/catalog/books": "/api/catalog",
                "/api/catalog/filters": "/api/catalog",
                "/api/me": "/api/catalog",
                "/api/me/home": "/api/catalog",
                "/api/me/library": "/api/catalog",
                "/api/me/library/:book_id/:field": "/api/catalog",
                "/api/me/library/:book_id": "/api/catalog",
                "/api/me/reviews/:book_id": "/api/catalog",
                "/api/books/:book_id/reviews": "/api/catalog",
                "/api/clubs/public": "/api/catalog",
                "/api/me/clubs": "/api/catalog",
                "/api/me/clubs/:club_id": "/api/catalog",
                "/api/me/clubs/:club_id/:action": "/api/catalog",
                "/api/me/club-posts/:post_id/:action": "/api/catalog",
                "/api/me/clubs/:club_id/members/:user_id": "/api/catalog",
                "/api/me/club-meetings/:meeting_id": "/api/catalog",
                "/api/me/club-bookmarks/:bookmark_id": "/api/catalog",
                "/api/me/social/:path*": "/api/catalog",
                "/api/me/profile/:path*": "/api/catalog",
                "/api/profiles/:path*": "/api/catalog",
                "/api/collections/:path*": "/api/catalog",
                "/api/notebook/:path*": "/api/catalog",
                "/api/explore/:path*": "/api/catalog",
                "/api/editor/:path*": "/api/catalog",
                "/api/me/reader/:path*": "/api/catalog",
                "/health": "/api/catalog",
                "/librelula/images/covers/:path*": "/images/covers/:path*",
            })
            self.assertEqual(manifest["production_deployed"], False)
            with self.assertRaises(FileExistsError):
                prepare(root, build, output, allowlist)
            with self.assertRaisesRegex(ValueError, "Hash mismatch"):
                prepare(root, build, output.with_name("mismatch"), [dict(item, sha256="0" * 64) for item in allowlist])
            with self.assertRaisesRegex(ValueError, "Invalid public path"):
                prepare(root, build, output.with_name("outside"), [*allowlist, {"path": "assets/../index.html", "sha256": "0" * 64}])
            with mock.patch("prepare_vercel.Path.is_symlink", autospec=True, side_effect=lambda path: path == build / "assets"):
                with self.assertRaisesRegex(ValueError, "Linked path"):
                    prepare(root, build, output.with_name("linked"), allowlist)


if __name__ == "__main__":
    unittest.main()
