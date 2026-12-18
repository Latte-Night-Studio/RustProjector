#!/usr/bin/env python3
"""Download a Bible translation from bolls.life and convert it to `.rpbible`.

RustProjector already imports `.rpbible` files from
**Біблія → Імпортувати Біблію...**.  This helper creates such a file from a
translation hosted on bolls.life.

The script uses the full-translation JSON endpoint recommended by bolls.life
instead of downloading every chapter separately.  Downloaded source files are
cached under `dist/bibles/cache/` so repeated conversions are instant.

Examples:
    python scripts/bolls-bible-to-rpbible.py UMT
    python scripts/bolls-bible-to-rpbible.py UKRK --name "Біблія (Куліш, 1903)"
    python scripts/bolls-bible-to-rpbible.py UMT --input C:\\Temp\\UMT.json

The generated file is written to `dist/bibles/<slug>.rpbible` by default.
`dist/` is ignored by Git, so the Bible text is not committed to the repo.

Copyright note: bolls.life is only a source.  The rights to each translation
belong to its publisher.  Check the publisher's terms before redistributing a
generated file; this tool is intended for creating files for local use.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
import urllib.request
from html.parser import HTMLParser
from pathlib import Path

API = "https://bolls.life"
USER_AGENT = (
    "RustProjector-bible-converter/1.0 "
    "(https://github.com/Latte-Night-Studio/RustProjector)"
)
ROOT = Path(__file__).resolve().parent.parent
DEFAULT_OUT_DIR = ROOT / "dist" / "bibles"
DEFAULT_CACHE_DIR = DEFAULT_OUT_DIR / "cache"

BOOK_NAMES_UK = [
    "Буття", "Вихід", "Левит", "Числа", "Повторення Закону", "Ісус Навин",
    "Судді", "Рут", "1 Самуїлова", "2 Самуїлова", "1 Царів", "2 Царів",
    "1 Хронік", "2 Хронік", "Ездра", "Неемія", "Естер", "Йов", "Псалми",
    "Приповісті", "Екклезіяст", "Пісня над піснями", "Ісая", "Єремія",
    "Плач Єремії", "Єзекіїль", "Даниїл", "Осія", "Йоіл", "Амос", "Овдій",
    "Йона", "Михей", "Наум", "Авакум", "Софонія", "Огій", "Захарія",
    "Малахія", "Матвій", "Марко", "Лука", "Іван", "Дії", "Римлян",
    "1 Коринтян", "2 Коринтян", "Галатів", "Ефесян", "Филип'ян", "Колосян",
    "1 Солунян", "2 Солунян", "1 Тимофія", "2 Тимофія", "Тита", "Филимона",
    "Євреїв", "Якова", "1 Петра", "2 Петра", "1 Івана", "2 Івана", "3 Івана",
    "Юди", "Об'явлення",
]


class _TextExtractor(HTMLParser):
    """Turn a small HTML fragment into plain text.

    bolls.life returns verse text as HTML (`<br>`, `<b>`, `<i>`, sometimes
    footnotes in `<sup>`).  RustProjector displays plain text, so tags are
    removed, `<br>` becomes a space and footnote contents are skipped.
    """

    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self._parts: list[str] = []
        self._skip = 0

    def handle_starttag(self, tag: str, attrs) -> None:  # noqa: ANN001
        tag = tag.lower()
        if tag in {"script", "style", "sup"}:
            self._skip += 1
        elif not self._skip and tag in {"br", "p", "div", "li"}:
            self._parts.append(" ")

    def handle_endtag(self, tag: str) -> None:
        tag = tag.lower()
        if tag in {"script", "style", "sup"}:
            self._skip = max(0, self._skip - 1)
        elif not self._skip and tag in {"p", "div", "li"}:
            self._parts.append(" ")

    def handle_data(self, data: str) -> None:
        if not self._skip:
            self._parts.append(data)

    def text(self) -> str:
        return "".join(self._parts)


def clean_verse_text(raw: str) -> str:
    parser = _TextExtractor()
    parser.feed(raw or "")
    parser.close()
    text = parser.text().replace("\xa0", " ").replace("\u200b", "")
    return re.sub(r"\s+", " ", text).strip()


def fetch_bytes(url: str, cache_path: Path, force: bool) -> bytes:
    if cache_path.exists() and not force:
        print(f"  cache: {cache_path}")
        return cache_path.read_bytes()
    print(f"  download: {url}")
    request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(request, timeout=180) as response:
        data = response.read()
    cache_path.parent.mkdir(parents=True, exist_ok=True)
    cache_path.write_bytes(data)
    return data


def load_json(source: str | Path, cache_path: Path, force: bool):
    if isinstance(source, Path):
        return json.loads(source.read_text(encoding="utf-8"))
    return json.loads(fetch_bytes(source, cache_path, force))


def load_languages(cache_dir: Path, force: bool):
    path = cache_dir / "languages.json"
    return load_json(f"{API}/static/bolls/app/views/languages.json", path, force)


def find_translation(languages, slug: str):
    wanted = slug.casefold()
    for language in languages:
        for translation in language.get("translations", []):
            if str(translation.get("short_name", "")).casefold() == wanted:
                return translation, str(language.get("language", ""))
    return {}, ""


def print_translations(languages) -> None:
    for language in languages:
        title = str(language.get("language", ""))
        if "Україн" not in title and "Ukrainian" not in title:
            continue
        print(title)
        for translation in language.get("translations", []):
            print(f"  {translation.get('short_name', '?'):6}  {translation.get('full_name', '')}")


def build_payload(
    slug: str,
    verses_data,
    books_data,
    translation: dict,
    language: str,
    name: str | None,
    abbreviation: str | None,
    information: str | None,
) -> dict:
    if isinstance(verses_data, dict):
        verses_data = verses_data.get("verses", [])
    if not isinstance(verses_data, list) or not verses_data:
        raise SystemExit(f"No verses returned for {slug}")

    books_by_id: dict[int, dict] = {}
    for book in books_data or []:
        try:
            book_id = int(book["bookid"])
        except (KeyError, TypeError, ValueError):
            continue
        books_by_id[book_id] = book

    verses: list[dict] = []
    seen_ids: set[str] = set()
    chapter_max: dict[int, int] = {}
    skipped = 0
    for row in verses_data:
        try:
            book = int(row["book"])
            chapter = int(row["chapter"])
            verse = int(row["verse"])
        except (KeyError, TypeError, ValueError):
            skipped += 1
            continue
        text = clean_verse_text(str(row.get("text") or ""))
        if not text or book <= 0 or chapter <= 0 or verse <= 0:
            skipped += 1
            continue
        verse_id = f"{book}:{chapter}:{verse}"
        if verse_id in seen_ids:
            skipped += 1
            continue
        seen_ids.add(verse_id)
        verses.append(
            {
                "verse_id": verse_id,
                "book": book,
                "chapter": chapter,
                "verse_number": verse,
                "verse_text": text,
            }
        )
        chapter_max[book] = max(chapter_max.get(book, 0), chapter)

    if not verses:
        raise SystemExit(f"No usable verses returned for {slug}")

    verses.sort(key=lambda item: (item["book"], item["chapter"], item["verse_number"]))

    books: list[dict] = []
    for book_id in sorted(set(books_by_id) | set(chapter_max)):
        info = books_by_id.get(book_id, {})
        book_name = str(info.get("name", "")).strip()
        if not book_name:
            book_name = (
                BOOK_NAMES_UK[book_id - 1]
                if 1 <= book_id <= len(BOOK_NAMES_UK)
                else f"Книга {book_id}"
            )
        try:
            chapter_count = int(info.get("chapters", 0))
        except (TypeError, ValueError):
            chapter_count = 0
        chapter_count = max(chapter_count, chapter_max.get(book_id, 0))
        books.append(
            {
                "book_id": book_id,
                "book": book_name,
                "chapter_count": chapter_count,
            }
        )

    full_name = str(translation.get("full_name", "")).strip() or slug
    if not information:
        information = (
            f"{full_name}. Джерело: bolls.life ({slug}). "
            "Права на текст належать правовласнику перекладу; "
            "перед розповсюдженням перевірте умови використання."
        )

    payload = {
        "format": "rustprojector.bible",
        "version": 1,
        "name": name or full_name,
        "abbreviation": abbreviation or slug.upper(),
        "information": information,
        "right_to_left": translation.get("dir") == "rtl",
        "books": books,
        "verses": verses,
    }
    print(
        f"  books: {len(books)}, verses: {len(verses)}, "
        f"skipped: {skipped}, language: {language or 'unknown'}"
    )
    return payload


def main() -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")

    parser = argparse.ArgumentParser(
        description="Download a bolls.life translation and create a .rpbible file."
    )
    parser.add_argument("slug", nargs="?", help="bolls.life translation code, e.g. UMT or UKRK")
    parser.add_argument("--list", action="store_true", help="list available Ukrainian translations")
    parser.add_argument("--output", type=Path, help="output .rpbible path")
    parser.add_argument("--name", help="Bible version name shown in RustProjector")
    parser.add_argument("--abbreviation", help="short abbreviation shown in RustProjector")
    parser.add_argument("--info", help="information text stored in the .rpbible file")
    parser.add_argument("--input", type=Path, help="use an already downloaded translation JSON")
    parser.add_argument("--books-json", type=Path, help="use an already downloaded get-books JSON")
    parser.add_argument("--cache-dir", type=Path, default=DEFAULT_CACHE_DIR)
    parser.add_argument("--force", action="store_true", help="ignore cached downloads")
    parser.add_argument("--pretty", action="store_true", help="write indented JSON")
    args = parser.parse_args()

    languages = load_languages(args.cache_dir, args.force)
    if args.list:
        print_translations(languages)
        return 0
    if not args.slug:
        parser.error("provide a translation code (or use --list)")

    slug = args.slug.strip()
    translation, language = find_translation(languages, slug)
    if not translation:
        print(f"Warning: {slug} is not in the bolls.life translation list", file=sys.stderr)

    if args.input:
        verses_data = load_json(args.input, Path(), args.force)
    else:
        verses_data = load_json(
            f"{API}/static/translations/{slug}.json",
            args.cache_dir / f"{slug}.json",
            args.force,
        )

    if args.books_json:
        books_data = load_json(args.books_json, Path(), args.force)
    else:
        books_data = load_json(
            f"{API}/get-books/{slug}/",
            args.cache_dir / f"{slug}-books.json",
            args.force,
        )

    payload = build_payload(
        slug=slug,
        verses_data=verses_data,
        books_data=books_data,
        translation=translation,
        language=language,
        name=args.name,
        abbreviation=args.abbreviation,
        information=args.info,
    )

    output = args.output or DEFAULT_OUT_DIR / f"{slug}.rpbible"
    output.parent.mkdir(parents=True, exist_ok=True)
    with output.open("w", encoding="utf-8", newline="\n") as handle:
        if args.pretty:
            json.dump(payload, handle, ensure_ascii=False, indent=2)
        else:
            json.dump(payload, handle, ensure_ascii=False, separators=(",", ":"))
        handle.write("\n")

    size_mb = output.stat().st_size / (1024 * 1024)
    print(f"\nCreated: {output}")
    print(f"Size:    {size_mb:.1f} MB")
    print("Import:  RustProjector → Біблія → Імпортувати Біблію...")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
