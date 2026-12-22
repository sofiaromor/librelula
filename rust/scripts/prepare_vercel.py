"""Package native Rust source and the tested frontend; never copy the repo root.

Uses only explicit source/public paths. No .env, credentials, targets, database
files, user uploads or existing deployment state are discovered or copied.
"""
import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import stat


SOURCE_FILES = (
    ("rust/vercel/Cargo.lock", "Cargo.lock"),
    ("rust/vercel/api/catalog.rs", "api/catalog.rs"),
    ("rust/Cargo.toml", "rust/Cargo.toml"),
    *((name, name) for name in (
        "rust/src/lib.rs", "rust/src/main.rs", "rust/src/session.rs", "rust/src/library_writes.rs", "rust/src/reviews.rs", "rust/src/review_read.rs", "rust/src/clubs.rs", "rust/src/clubs_hub.rs", "rust/src/club_detail.rs", "rust/src/club_writes.rs", "rust/src/club_admin.rs", "rust/src/club_readings.rs", "rust/src/original_catalog.rs",
        "rust/src/ui.rs", "rust/static/app.css",
    )),
)


def reject_links(path):
    for component in (*reversed(path.parents), path):
        if component.is_symlink() or getattr(component.lstat(), "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT:
            raise ValueError(f"Linked path: {component}")


def file_bytes(path):
    reject_links(path)
    if not path.is_file():
        raise ValueError(f"Not a regular file: {path}")
    return path.read_bytes()


def approved_public_files(root, build, allowlist):
    names = set()
    files = {}
    for item in allowlist:
        name, expected = item["path"], item["sha256"]
        path = PurePosixPath(name)
        if (path.as_posix() != name
                or not all(re.fullmatch(r"[A-Za-z0-9_][A-Za-z0-9_.-]*", part) and not part.endswith(".") for part in path.parts)
                or not (name == "index.html" or name.startswith(("assets/", "images/")))
                or name.casefold() in names):
            raise ValueError(f"Invalid public path: {name}")
        source = (root if name.startswith("images/") else build) / path
        data = file_bytes(source)
        if hashlib.sha256(data).hexdigest() != expected:
            raise ValueError(f"Hash mismatch: {name}")
        names.add(name.casefold())
        files[f"public/{name}"] = data
    if "public/index.html" not in files or not any(name.startswith("public/assets/") for name in files):
        raise ValueError("The manifest must include index.html and frontend assets")
    return files


def prepare(root, build, output, allowlist):
    root, build, output = root.absolute(), build.absolute(), output.absolute()
    if not output.is_relative_to(root / "rust/.local") or output.resolve() != output or ".." in output.parts:
        raise ValueError("The staging directory must be under rust/.local")
    if output.exists():
        raise FileExistsError("Use a new staging directory; never replace a submitted job")
    files = approved_public_files(root, build, allowlist)
    cargo = file_bytes(root / "rust/vercel/Cargo.toml").decode("utf-8")
    if cargo.count('path = ".."') != 1:
        raise ValueError("Unexpected native adapter dependency layout")
    config = {
        "$schema": "https://openapi.vercel.sh/vercel.json",
        "framework": None,
        "installCommand": "",
        "buildCommand": "",
        "outputDirectory": "public",
        # Dublín: la misma región que la base de datos (Supabase, eu-west-1).
        "regions": ["dub1"],
        "functions": {"api/catalog.rs": {"maxDuration": 30}},
        "rewrites": [
            {"source": "/librelula/images/covers/:path*", "destination": "/images/covers/:path*"},
            *({"source": path, "destination": "/api/catalog"} for path in ["/api/catalog/books", "/api/catalog/filters", "/api/me", "/api/me/library", "/api/me/library/:book_id/:field", "/api/me/library/:book_id", "/api/me/reviews/:book_id", "/api/books/:book_id/reviews", "/api/clubs/public", "/api/me/clubs", "/api/me/clubs/:club_id", "/api/me/clubs/:club_id/:action", "/api/me/club-posts/:post_id/:action", "/api/me/clubs/:club_id/members/:user_id", "/api/me/club-meetings/:meeting_id", "/api/me/club-bookmarks/:bookmark_id", "/health"]),
        ],
        "redirects": [{"source": path, "destination": "/", "permanent": False} for path in ["/index.php", "/librelula/index.php"]],
    }
    files["Cargo.toml"] = cargo.replace('path = ".."', 'path = "rust"').encode()
    files.update({target: file_bytes(root / source) for source, target in SOURCE_FILES})
    files["vercel.json"] = json.dumps(config, indent=2).encode()
    output.mkdir(parents=True)
    for target, data in files.items():
        destination = output / target
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_bytes(data)
    manifest = {
        "purpose": "native-rust-preview", "production_deployed": False,
        "source_root": str(root), "stage": str(output), "vercel_config": config,
        "files": [{"path": path.relative_to(output).as_posix(), "sha256": hashlib.sha256(path.read_bytes()).hexdigest()} for path in sorted(output.rglob("*")) if path.is_file()],
    }
    return manifest


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--manifest", type=Path, required=True)
    parser.add_argument("--public-manifest", type=Path, required=True, help="Reviewed JSON with files [{path, sha256}] relative to the public root")
    arguments = parser.parse_args()
    repository = Path(__file__).resolve().parents[2]
    allowlist = json.loads(arguments.public_manifest.read_text(encoding="utf-8"))["files"]
    result = prepare(repository, repository / "rust/.local/catalog-original-dist", arguments.output, allowlist)
    arguments.manifest.parent.mkdir(parents=True, exist_ok=True)
    arguments.manifest.write_text(json.dumps(result, indent=2), encoding="utf-8")
    print(json.dumps({"stage": result["stage"], "files": len(result["files"]), "production_deployed": False}))
