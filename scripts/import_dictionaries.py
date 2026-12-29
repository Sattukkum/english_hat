#!/usr/bin/env python3
"""Import source vocabulary into three intermediate JSON datasets."""

import argparse
from collections import Counter, deque
import csv
from dataclasses import dataclass, field
from datetime import datetime, timezone
from email.utils import parsedate_to_datetime
from hashlib import sha256
import io
import json
from pathlib import Path
import re
import sys
from tempfile import NamedTemporaryFile
import time
import unicodedata
from urllib.error import HTTPError, URLError
from urllib.parse import urlencode
from urllib.request import Request, urlopen


PROJECT_ROOT = Path(__file__).resolve().parents[1]
DEFAULT_OUTPUT = PROJECT_ROOT / "data" / "dictionary-import"
REPOSITORY = "https://github.com/openlanguageprofiles/olp-en-cefrj"
API = "https://en.wiktionary.org/w/api.php"
WIKI = "https://en.wiktionary.org/"
CC_BY_SA = "https://creativecommons.org/licenses/by-sa/4.0/"
LEVELS = ("A1", "A2", "B1", "B2", "C1", "C2")
KINDS = {
    "word": "words.json",
    "phrasal_verb": "phrasal_verbs.json",
    "idiom": "idioms.json",
}
WIKI_ROOTS = {
    "phrasal_verb": "Category:English phrasal verbs",
    "idiom": "Category:English idioms",
}
WIKI_SOURCE = {
    "id": "wiktionary",
    "name": "English Wiktionary",
    "attribution": "English Wiktionary contributors",
    "url": WIKI,
    "license": "CC BY-SA 4.0",
    "license_url": CC_BY_SA,
    "terms_url": "https://foundation.wikimedia.org/wiki/Policy:Terms_of_Use",
}
CSV_SOURCES = {
    "cefrj": {
        "name": "CEFR-J Wordlist Version 1.5",
        "filename": "cefrj-vocabulary-profile-1.5.csv",
        "attribution": "Yukio Tono (Tono Laboratory, Tokyo University of Foreign Studies)",
        "license": "CEFR-J source terms (use with proper citation)",
        "license_url": REPOSITORY + "#terms-of-use",
        "levels": LEVELS[:4],
    },
    "octanove": {
        "name": "Octanove Vocabulary Profile C1/C2 Version 1.0",
        "filename": "octanove-vocabulary-profile-c1c2-1.0.csv",
        "attribution": "Octanove Labs",
        "license": "CC BY-SA 4.0",
        "license_url": CC_BY_SA,
        "levels": LEVELS[4:],
    },
}
EXCLUDED_POS = {
    "article": "article",
    "pronoun": "pronoun",
    "proper noun": "proper_noun",
    "abbreviation": "abbreviation",
    "initialism": "abbreviation",
    "acronym": "abbreviation",
}
EXCLUDED_CATEGORIES = {
    "English articles": "article",
    "English pronouns": "pronoun",
    "English proper nouns": "proper_noun",
    "English abbreviations": "abbreviation",
    "English initialisms": "abbreviation",
    "English acronyms": "abbreviation",
    "English archaic terms": "archaic",
    "English obsolete terms": "obsolete",
    "English dated terms": "dated",
    "English vulgarities": "vulgar",
    "English swear words": "vulgar",
    "English offensive terms": "offensive",
    "English derogatory terms": "derogatory",
}
WIKI_POS = {
    "English nouns": "noun",
    "English verbs": "verb",
    "English adjectives": "adjective",
    "English adverbs": "adverb",
    "English conjunctions": "conjunction",
    "English prepositions": "preposition",
    "English interjections": "interjection",
    "English numerals": "number",
    "English determiners": "determiner",
    "English particles": "particle",
    "English phrases": "phrase",
}
APOSTROPHES = str.maketrans({"’": "'", "ʼ": "'"})
DOTTED_ABBREVIATION = re.compile(r"(?:[a-zA-Z]\.){2,}[a-zA-Z]?")
UPPERCASE_ABBREVIATION = re.compile(r"[A-Z]{2,}(?:-[A-Z]{2,})*")
HONORIFICS = {"dr", "mr", "mrs", "ms"}
CSV_POS_ALIASES = {
    "be-verb": "verb",
    "do-verb": "verb",
    "have-verb": "verb",
    "modal auxiliary": "verb",
    "infinitive-to": "particle",
}
CSV_POS = set(WIKI_POS.values()) | set(CSV_POS_ALIASES) | set(EXCLUDED_POS)
SENSE_POS = CSV_POS | {
    "numeral", "proverb", "idiom", "contraction", "prefix", "suffix",
    "letter", "symbol", "punctuation mark", "prepositional phrase",
    "adverbial phrase", "verb phrase", "noun phrase",
}
HEADING = re.compile(r"^(={2,6})\s*([^=]+?)\s*\1\s*$")
DEFINITION_LINE = re.compile(r"^#\s*([^#:*\s].*)")
LABEL = re.compile(r"\{\{(?:lb|lbl|label|tlb|term-label)\|en\|([^{}]*)\}\}")
ABBREVIATION_TEMPLATE = re.compile(r"\{\{(?:abbreviation|initialism|acronym|short) of\|en(?:\||\}\})")
OLD_FORM_TEMPLATE = re.compile(r"\{\{(?:obsolete|archaic|dated) (?:form|spelling) of\|en(?:\||\}\})")
USAGE_LABELS = {
    "archaic": "archaic",
    "obsolete": "obsolete",
    "dated": "dated",
    "vulgar": "vulgar",
    "vulgar slang": "vulgar",
    "offensive": "offensive",
    "derogatory": "derogatory",
}


class ImportFailure(Exception):
    """The upstream data could not be read completely."""


def write_atomic(path, contents):
    path.parent.mkdir(parents=True, exist_ok=True)
    with NamedTemporaryFile(dir=path.parent, delete=False) as file:
        temp_path = Path(file.name)
        try:
            file.write(contents)
            file.close()
            temp_path.replace(path)
        finally:
            temp_path.unlink(missing_ok=True)


def retry_delay(header, attempt):
    if header:
        try:
            return max(0, int(header))
        except ValueError:
            try:
                return max(0, (parsedate_to_datetime(header) -
                               datetime.now(timezone.utc)).total_seconds())
            except (TypeError, ValueError, OverflowError):
                pass
    return 2 ** attempt


class Client:
    def __init__(self, cache_dir, refresh):
        self.cache_dir = cache_dir
        self.refresh = refresh

    def fetch(self, url, parse):
        path = self.cache_dir / sha256(url.encode()).hexdigest()
        if path.exists() and not self.refresh:
            return parse(path.read_bytes())

        request = Request(url, headers={
            "User-Agent": (
                "EnglishHatDictionaryImport/1.0 "
                "(https://github.com/Sattukkum/english_hat)"
            ),
        })
        for attempt in range(5):
            header = None
            try:
                with urlopen(request, timeout=45) as response:
                    data = response.read()
                result = parse(data)
                write_atomic(path, data)
                return result
            except HTTPError as error:
                if error.code not in {429, 500, 502, 503, 504}:
                    raise ImportFailure(f"HTTP {error.code}: {url}") from error
                header = error.headers.get("Retry-After")
                detail = f"HTTP {error.code}"
            except (URLError, TimeoutError) as error:
                detail = str(error)
            except TemporaryApiError as error:
                detail = str(error)
            if attempt < 4:
                time.sleep(retry_delay(header, attempt))
        raise ImportFailure(f"{detail}: {url}")

    def wiki(self, parameters):
        url = API + "?" + urlencode({
            "action": "query", "format": "json", "formatversion": 2,
            "maxlag": 5, **parameters,
        })
        return self.fetch(url, decode_wiki)


class TemporaryApiError(Exception):
    """MediaWiki asked the client to try again later."""


def decode_wiki(data):
    result = json.loads(data)
    if "error" in result:
        code = result["error"]["code"]
        if code in {"maxlag", "ratelimited", "readonly"}:
            raise TemporaryApiError(code)
        raise ImportFailure(f"MediaWiki: {code}: {result['error']['info']}")
    if "warnings" in result:
        raise ImportFailure(f"MediaWiki: {result['warnings']}")
    return result


def paginated(query, parameters, result_key):
    continuation = {}
    seen = set()
    while True:
        result = query({**parameters, **continuation})
        yield from result.get("query", {}).get(result_key, [])
        continuation = result.get("continue", {})
        if not continuation:
            return
        token = tuple(sorted(continuation.items()))
        if token in seen:
            raise ImportFailure("MediaWiki вернул повторяющийся токен пагинации")
        seen.add(token)


def normalize(text):
    return " ".join(unicodedata.normalize("NFC", text).translate(APOSTROPHES).split())


def exclusion(text, part_of_speech=None):
    if part_of_speech in EXCLUDED_POS:
        return EXCLUDED_POS[part_of_speech]
    if not any(character.isalpha() for character in text):
        return "nonword"
    if text.casefold() in {"a", "an", "the"}:
        return "article"
    if (
        DOTTED_ABBREVIATION.fullmatch(text)
        or UPPERCASE_ABBREVIATION.fullmatch(text)
        or text.casefold().removesuffix(".") in HONORIFICS
    ):
        return "abbreviation"
    return None


def wiki_exclusions(query, terms):
    exclusions = {}
    proper_nouns = "English proper nouns"
    capitalized = sorted(term for term in terms if term[:1].isupper())
    for start in range(0, len(capitalized), 50):
        result = query({
            "titles": "|".join(capitalized[start:start + 50]),
            "prop": "categories",
            "clcategories": f"Category:{proper_nouns}",
            "cllimit": "max",
        })
        for page in result.get("query", {}).get("pages", []):
            if page.get("categories"):
                exclusions[normalize(page["title"])] = EXCLUDED_CATEGORIES[proper_nouns]
    for category, reason in EXCLUDED_CATEGORIES.items():
        if category == proper_nouns:
            continue
        members = paginated(query, {
            "list": "categorymembers",
            "cmtitle": f"Category:{category}",
            "cmnamespace": 0,
            "cmtype": "page",
            "cmprop": "title",
            "cmlimit": "max",
        }, "categorymembers")
        for member in members:
            title = normalize(member["title"])
            if title in terms:
                exclusions.setdefault(title, reason)
    return exclusions


def wiki_members(query, root):
    pending = deque([root])
    seen_categories = {root}
    pages = {}
    lookup_categories = "|".join(
        f"Category:{name}" for name in (*EXCLUDED_CATEGORIES, *WIKI_POS)
    )
    while pending:
        category = pending.popleft()
        for page in paginated(query, {
            "generator": "categorymembers",
            "gcmtitle": category,
            "gcmtype": "page|subcat",
            "gcmnamespace": "0|14",
            "gcmlimit": "max",
            "prop": "categories",
            "clcategories": lookup_categories,
            "cllimit": "max",
        }, "pages"):
            title = page["title"]
            if page["ns"] == 14 and title not in seen_categories:
                seen_categories.add(title)
                pending.append(title)
            if page["ns"] != 0 or page.get("missing"):
                continue
            member = pages.setdefault(page["pageid"], {
                "title": title, "categories": set(), "member_of": set(),
            })
            member["member_of"].add(category)
            member["categories"].update(
                tag["title"].removeprefix("Category:")
                for tag in page.get("categories", [])
            )
    return pages, len(seen_categories)


def english_senses(wikitext):
    english = False
    part = ""
    senses = set()
    for line in wikitext.splitlines():
        heading = HEADING.fullmatch(line)
        if heading:
            depth, name = heading.groups()
            if len(depth) == 2:
                english = name == "English"
            part = name.casefold()
            continue
        if not english or part not in SENSE_POS:
            continue
        definition = DEFINITION_LINE.match(line)
        if not definition:
            continue
        definition_text = definition[1]
        labels = [
            label.strip().casefold()
            for group in LABEL.findall(definition_text)
            for label in group.split("|")
        ]
        reason = EXCLUDED_POS.get(part) or next(
            (USAGE_LABELS[label] for label in labels if label in USAGE_LABELS),
            None,
        )
        if not reason and ABBREVIATION_TEMPLATE.search(definition_text):
            reason = "abbreviation"
        if not reason and OLD_FORM_TEMPLATE.search(definition_text):
            reason = "obsolete"
        senses.add(("number" if part == "numeral" else part, reason))
    return senses


def wiki_senses(query, titles):
    results = {}
    titles = sorted(titles)
    for start in range(0, len(titles), 40):
        pages = paginated(query, {
            "titles": "|".join(titles[start:start + 40]),
            "prop": "revisions",
            "rvprop": "content",
            "rvslots": "main",
        }, "pages")
        for page in pages:
            if page.get("revisions"):
                content = page["revisions"][0]["slots"]["main"].get("content", "")
                results[normalize(page["title"])] = english_senses(content)
    return results


def sense_exclusion(category_reason, senses, pos=None):
    if not category_reason:
        return None
    # A category can describe one sense while another remains suitable.
    matching = {reason for part, reason in senses if pos is None or part == pos}
    if not matching:
        return category_reason
    if None in matching:
        return None
    return category_reason if category_reason in matching else sorted(matching)[0]


@dataclass(frozen=True, order=True)
class CsvCandidate:
    source: str
    headword: str
    text: str
    level: str
    raw_pos: str


def read_csv(data, source, allowed_levels):
    rows = csv.DictReader(io.StringIO(data.decode("utf-8-sig"), newline=""))
    if not {"headword", "pos", "CEFR"} <= set(rows.fieldnames or ()):
        raise ImportFailure(f"Неожиданный набор столбцов в {source}")

    candidates = []
    row_count = 0
    for row in rows:
        headword = row["headword"]
        level = row["CEFR"]
        raw_pos = row["pos"]
        if None in (headword, level, raw_pos) or level.strip() not in allowed_levels:
            raise ImportFailure(f"Повреждённая строка {rows.line_num} в {source}")
        row_count += 1
        for variant in headword.split("/"):
            candidates.append(CsvCandidate(
                source, headword, normalize(variant), level.strip(), raw_pos.strip(),
            ))
    if not candidates:
        raise ImportFailure(f"Пустой CSV: {source}")
    return candidates, row_count


@dataclass
class Dataset:
    entries: dict = field(default_factory=dict)
    excluded: Counter = field(default_factory=Counter)
    reviewed: int = 0

    def add(self, text, parts, level, evidence):
        key = text.casefold()
        entry = self.entries.setdefault(key, {
            "text": text, "variants": set(), "parts_of_speech": set(),
            "levels": set(), "attestations": {},
        })
        entry["variants"].add(text)
        entry["parts_of_speech"].update(parts)
        if level:
            entry["levels"].add(level)
        entry["attestations"][json.dumps(evidence, sort_keys=True)] = evidence

    def records(self):
        for _, entry in sorted(self.entries.items()):
            yield {
                "text": entry["text"],
                "variants": sorted(entry["variants"]),
                "parts_of_speech": sorted(entry["parts_of_speech"]),
                "levels": [level for level in LEVELS if level in entry["levels"]],
                "attestations": [
                    attest for _, attest in sorted(entry["attestations"].items())
                ],
            }


def words_dataset(candidates, exclusions, senses):
    dataset = Dataset()
    for candidate in sorted(candidates):
        dataset.reviewed += 1
        pos = candidate.raw_pos.casefold()
        normalized_pos = CSV_POS_ALIASES.get(pos, pos) if pos in CSV_POS else None
        reason = exclusion(candidate.text, pos) or sense_exclusion(
            exclusions.get(candidate.text), senses.get(candidate.text, ()), normalized_pos,
        )
        if reason:
            dataset.excluded[reason] += 1
            continue
        parts = [normalized_pos] if normalized_pos else []
        dataset.add(candidate.text, parts, candidate.level, {
            "source": candidate.source,
            "original_headword": candidate.headword,
            "source_part_of_speech": candidate.raw_pos or None,
            "parts_of_speech": parts,
            "level": candidate.level,
        })
    return dataset


def wiki_dataset(pages, kind, senses):
    dataset = Dataset()
    for page_id, member in sorted(pages.items()):
        dataset.reviewed += 1
        title = member["title"]
        tags = member["categories"]
        text = normalize(title)
        category_reason = next(
            (reason for tag, reason in EXCLUDED_CATEGORIES.items() if tag in tags),
            None,
        )
        reason = exclusion(text) or sense_exclusion(
            category_reason, senses.get(text, ()), "verb" if kind == "phrasal_verb" else None,
        )
        if reason:
            dataset.excluded[reason] += 1
            continue
        parts = {pos for tag, pos in WIKI_POS.items() if tag in tags}
        if kind == "phrasal_verb":
            parts.add("verb")
        dataset.add(text, parts, None, {
            "source": "wiktionary",
            "original_title": title,
            "url": f"{WIKI}?curid={page_id}",
            "categories": sorted(member["member_of"]),
            "parts_of_speech": sorted(parts),
        })
    return dataset


def print_stats(filename, dataset, records):
    levels = Counter(level for entry in records for level in entry["levels"])
    parts = Counter(pos for entry in records for pos in entry["parts_of_speech"])
    unmarked = sum(not entry["levels"] for entry in records)
    unknown_pos = sum(not entry["parts_of_speech"] for entry in records)
    excluded = dataset.excluded.total()
    merged = dataset.reviewed - excluded - len(records)
    print(f"{filename}: {len(records)} записей, исключено {excluded}, объединено {merged}")
    level_counts = [f"{level} {levels[level]}" for level in LEVELS]
    print("  CEFR — " + ", ".join([*level_counts, f"без уровня {unmarked}"]))
    print("  Части речи —", ", ".join(
        f"{pos} {count}" for pos, count in sorted(parts.items())
    ), f"(без метки {unknown_pos})")
    if excluded:
        print("  Исключения —", ", ".join(
            f"{reason} {count}" for reason, count in sorted(dataset.excluded.items())
        ))


def run(output_dir, cache_dir, refresh):
    client = Client(cache_dir, refresh)
    candidates = []
    sources = []
    for source_id, metadata in CSV_SOURCES.items():
        filename = metadata["filename"]
        url = f"https://raw.githubusercontent.com/openlanguageprofiles/olp-en-cefrj/master/{filename}"
        data = client.fetch(url, bytes)
        new_candidates, rows = read_csv(data, source_id, metadata["levels"])
        candidates.extend(new_candidates)
        sources.append({
            **metadata, "id": source_id, "url": url, "repository": REPOSITORY,
            "sha256": sha256(data).hexdigest(),
        })
        print(f"{filename}: {rows} исходных строк", flush=True)

    print("Wiktionary: проверка меток для обычных слов", flush=True)
    exclusions = wiki_exclusions(client.wiki, {candidate.text for candidate in candidates})
    pages_by_kind = {}
    flagged_titles = set(exclusions)
    for kind, root in WIKI_ROOTS.items():
        print(f"Wiktionary: загрузка {root}", flush=True)
        pages, category_count = wiki_members(client.wiki, root)
        if not pages:
            raise ImportFailure(f"Не получено ни одной статьи из {root}")
        print(f"  {len(pages)} уникальных статей, {category_count} категорий", flush=True)
        pages_by_kind[kind] = pages
        flagged_titles.update(
            member["title"] for member in pages.values()
            if member["categories"].intersection(EXCLUDED_CATEGORIES)
        )

    print(f"Wiktionary: проверка разметки значений в {len(flagged_titles)} статьях", flush=True)
    senses = wiki_senses(client.wiki, flagged_titles)
    datasets = {"word": (words_dataset(candidates, exclusions, senses), [
        *sources, {**WIKI_SOURCE, "role": "exclusion_metadata"},
    ])}
    for kind, pages in pages_by_kind.items():
        root = WIKI_ROOTS[kind]
        datasets[kind] = (wiki_dataset(pages, kind, senses), [{
            **WIKI_SOURCE,
            "category_url": WIKI + "wiki/" + root.replace(" ", "_"),
        }])

    for kind, (dataset, provenance) in datasets.items():
        filename = KINDS[kind]
        records = list(dataset.records())
        document = {
            "schema_version": 1,
            "language": "en",
            "kind": kind,
            "modifications": "Spelling normalized, unsuitable entries filtered, duplicates merged.",
            "sources": provenance,
            "entries": records,
        }
        contents = json.dumps(document, ensure_ascii=False, indent=2) + "\n"
        write_atomic(output_dir / filename, contents.encode("utf-8"))
        print_stats(filename, dataset, records)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output-dir", type=Path, default=DEFAULT_OUTPUT)
    parser.add_argument("--cache-dir", type=Path, help="default: OUTPUT_DIR/.cache")
    parser.add_argument("--refresh", action="store_true", help="ignore cached responses")
    args = parser.parse_args()
    try:
        run(args.output_dir, args.cache_dir or args.output_dir / ".cache", args.refresh)
    except (ImportFailure, OSError, ValueError) as error:
        parser.exit(1, f"Ошибка импорта: {error}\n")


if __name__ == "__main__":
    main()
