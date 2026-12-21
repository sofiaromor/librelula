"""Read-only contract comparison using an existing PUBLIC frontend bundle.

Does not load .env, read account tokens, fetch documents or modify database rows.
Uses direct HTTP only. Protected previews require separate authorized QA;
this script never creates or uses a deployment protection credential.
Reports contain only query criteria, counts and hashes, not keys or book bodies.
"""
import argparse
import concurrent.futures
import hashlib
import json
import math
from pathlib import Path
import re
import urllib.parse
import urllib.request


def digest(value):
    body = json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":")).encode()
    return hashlib.sha256(body).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--origin", default="http://127.0.0.1:3211")
    parser.add_argument("--public-config-bundle", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--full", action="store_true", help="Compare every approved catalog page")
    args = parser.parse_args()
    bundle = args.public_config_bundle.read_text(encoding="utf-8")
    urls = set(re.findall(r"https://[a-z0-9]+\.supabase\.co", bundle))
    keys = set(re.findall(r"sb_publishable_[A-Za-z0-9_-]+", bundle))
    if len(urls) != 1 or len(keys) != 1:
        raise SystemExit("The public bundle must identify exactly one project and publishable key.")
    base, key = next(iter(urls)), next(iter(keys))

    def rpc(name, payload):
        request = urllib.request.Request(
            f"{base}/rest/v1/rpc/{name}", data=json.dumps(payload).encode(),
            headers={"apikey": key, "Content-Type": "application/json"},
        )
        with urllib.request.urlopen(request, timeout=25) as response:
            return json.load(response)

    def local(params):
        query = urllib.parse.urlencode(params)
        with urllib.request.urlopen(f"{args.origin.rstrip('/')}/api/catalog/books?{query}", timeout=25) as response:
            return json.load(response)

    report = {"origin": args.origin, "mode": "read-only", "transport": "direct-http", "complete": False, "cases": [], "full_catalog": None}

    def save():
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")

    def compare(name, *, page=1, page_size=24, search="", genres=(), genre_mode="any", year="", book_id=""):
        original = rpc("catalog_books_page", {
            "p_page": page, "p_page_size": page_size, "p_search": search or None,
            "p_genres": list(genres), "p_genre_mode": genre_mode,
            "p_year": year or None, "p_book_id": book_id or None,
        })
        params = dict(page=page, page_size=page_size, search=search, genres="|".join(genres), genre_mode=genre_mode, year=year, book_id=book_id)
        expected = dict(ok=True, books=original["books"], total=original["total"], page=page, page_size=page_size, total_pages=math.ceil(original["total"] / page_size))
        actual = local(params)
        result = {"name": name, "query": params, "rows": len(original["books"]), "total": original["total"], "matches": actual == expected, "source_sha256": digest(expected), "rust_sha256": digest(actual)}
        return result, original["books"]

    def collect(name, **options):
        result, rows = compare(name, **options)
        report["cases"].append(result)
        save()
        if not result["matches"]:
            raise AssertionError(f"Contract mismatch: {name}; inspect counts and hashes in {args.output}")
        return rows

    initial = collect("default-page")
    collect("second-page", page=2)
    collect("search-title", search="Circe")
    collect("search-text", search="caos")
    collect("search-no-result", search="librelula_contract_probe_no_matching_book")
    filters = rpc("catalog_filter_options", {})
    genres = sorted(filters["genre_counts"])[:2]
    year = str(filters["years"][0]) if filters["years"] else ""
    collect("genres-any", genres=genres)
    collect("genres-all", genres=genres, genre_mode="all")
    collect("publication-year", year=year)
    collect("combined-criteria", search="a", genres=genres, year=year)
    collect("beyond-last-page", page=10_000)
    if initial:
        collect("selected-book", book_id=initial[0]["id"])
    if args.full:
        total = report["cases"][0]["total"]
        page_count = math.ceil(total / 60)
        tasks = list(range(1, page_count + 1))
        ids = []
        # Bounded parallel reads; persist each completed batch before continuing.
        with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
            for result, rows in pool.map(lambda number: compare(f"full-page-{number}", page=number, page_size=60), tasks):
                report["cases"].append(result)
                ids.extend(row["id"] for row in rows)
                save()
                if not result["matches"] or result["total"] != total:
                    raise AssertionError("Full catalog mismatch or catalog changed during comparison")
        report["full_catalog"] = {"declared_total": total, "pages_compared": page_count, "records_compared": len(ids), "unique_ids": len(set(ids))}
        save()
        if len(ids) != total or len(set(ids)) != total:
            raise AssertionError("Full catalog count differs from the declared total")
    report["complete"] = True
    save()
    print(json.dumps({"cases_matched": sum(case["matches"] for case in report["cases"]), "cases_total": len(report["cases"]), "full_catalog": report["full_catalog"], "report": str(args.output)}, ensure_ascii=False))


if __name__ == "__main__":
    main()
