import contextlib
import io
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from scripts import import_dictionaries as importer


class ImportDictionariesTest(unittest.TestCase):
    def test_merges_spellings_with_level_and_pos_provenance(self):
        candidates, rows = importer.read_csv(
            b"headword,pos,CEFR\ncolour/color,noun,A1\ncolour,verb,B2\n"
            b"it,pronoun,A1\nElizabeth,noun,B1\na.m./A.M.,adverb,A2\n"
            b"unclear,vern,B1\nwell-known,adjective,A2\n",
            "cefrj", importer.LEVELS[:4],
        )
        dataset = importer.words_dataset(candidates, {"Elizabeth": "proper_noun"}, {})
        entries = {entry["text"]: entry for entry in dataset.records()}

        self.assertEqual(rows, 7)
        self.assertEqual(set(entries), {"colour", "color", "unclear", "well-known"})
        self.assertEqual(entries["colour"]["levels"], ["A1", "B2"])
        self.assertEqual(entries["colour"]["parts_of_speech"], ["noun", "verb"])
        self.assertEqual({
            (a["level"], a["source_part_of_speech"])
            for a in entries["colour"]["attestations"]
        }, {("A1", "noun"), ("B2", "verb")})
        self.assertEqual(entries["unclear"]["parts_of_speech"], [])
        self.assertEqual(entries["unclear"]["attestations"][0]["source_part_of_speech"], "vern")
        self.assertEqual(dataset.excluded, {"abbreviation": 2, "pronoun": 1, "proper_noun": 1})

    def test_paginates_categories_and_merges_labels_before_filtering(self):
        root = "Category:English idioms"
        subcategory = "Category:English similes"

        def query(params):
            category = params["gcmtitle"]
            if category == subcategory:
                return {"query": {"pages": [
                    {"ns": 14, "title": root},
                    {"ns": 0, "pageid": 7, "title": "as good as gold"},
                    {"ns": 0, "pageid": 9, "title": "someone’s cup of tea"},
                ]}}
            if "clcontinue" in params:
                self.assertEqual(params["gcmcontinue"], "next-member")
                self.assertEqual(params["continue"], "next-request")
                return {"query": {"pages": [{
                    "ns": 0, "pageid": 8, "title": "current slang",
                    "categories": [{"title": "Category:English vulgarities"}],
                }]}}
            return {
                "continue": {
                    "continue": "next-request",
                    "gcmcontinue": "next-member",
                    "clcontinue": "next-label",
                },
                "query": {"pages": [
                    {"ns": 14, "title": subcategory},
                    {"ns": 0, "pageid": 7, "title": "as good as gold",
                     "categories": [{"title": "Category:English adjectives"}]},
                    {"ns": 0, "pageid": 8, "title": "current slang"},
                ]},
            }

        pages, categories = importer.wiki_members(query, root)
        dataset = importer.wiki_dataset(pages, "idiom", {})
        entries = list(dataset.records())
        self.assertEqual(categories, 2)
        self.assertEqual([entry["text"] for entry in entries], ["as good as gold", "someone's cup of tea"])
        self.assertEqual(entries[0]["parts_of_speech"], ["adjective"])
        self.assertEqual(entries[0]["levels"], [])
        self.assertEqual(entries[0]["attestations"][0]["categories"], [root, subcategory])
        self.assertEqual(dataset.excluded, {"vulgar": 1})

    def test_preserves_suitable_sense_of_flagged_homograph(self):
        senses = importer.english_senses(
            "==Other==\n===Verb===\n# A sense in a different language.\n"
            "==English==\n===Etymology 1===\n====Noun====\n# An everyday sense.\n"
            "#: An example without a label.\n"
            "===Etymology 2===\n====Verb====\n# {{lb|en|archaic}} An old sense.\n"
            "===Further reading===\n* A reference.\n"
        )
        self.assertEqual(senses, {("noun", None), ("verb", "archaic")})
        self.assertIsNone(importer.sense_exclusion("archaic", senses, "noun"))
        self.assertEqual(importer.sense_exclusion("archaic", senses, "verb"), "archaic")
        self.assertIsNone(importer.sense_exclusion("archaic", senses))

    def test_filters_obvious_abbreviations_without_filtering_full_phrases(self):
        for text in ("DNA", "CD-ROM", "a.m.", "Mr", "Dr."):
            self.assertEqual(importer.exclusion(text), "abbreviation")
        for text in ("am", "CD player", "X-ray", "T-shirt"):
            self.assertIsNone(importer.exclusion(text))

    def test_handles_list_pagination_and_case_sensitive_exclusions(self):
        def query(params):
            if "titles" in params:
                self.assertEqual(params["titles"], "Polish")
                return {"query": {"pages": [{
                    "title": "Polish", "categories": [{"title": "Category:English proper nouns"}],
                }]}}
            if params["cmtitle"] == "Category:English dated terms":
                if "cmcontinue" in params:
                    self.assertEqual(params["cmcontinue"], "next")
                    return {"query": {"categorymembers": [{"title": "old term"}]}}
                return {"continue": {"cmcontinue": "next", "continue": "-||"}}
            return {}

        self.assertEqual(importer.wiki_exclusions(query, {"Polish", "polish", "old term"}), {
            "Polish": "proper_noun", "old term": "dated",
        })

    def test_exports_three_files_without_enriching_wiki_levels(self):
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory)
            with patch.object(importer, "Client") as client, contextlib.redirect_stdout(io.StringIO()) as log:
                client.return_value.fetch.side_effect = [
                    b"headword,pos,CEFR\ntry,verb,A1\n",
                    b"headword,pos,CEFR\ntry,noun,C1\n",
                ]

                def query(params):
                    title = params.get("gcmtitle")
                    if title:
                        expression = "try out" if title.endswith("verbs") else "out of the blue"
                        return {"query": {"pages": [{"pageid": 1, "ns": 0, "title": expression}]}}
                    return {}

                client.return_value.wiki.side_effect = query
                importer.run(output, output / ".cache", False)
            self.assertEqual({path.name for path in output.iterdir()}, set(importer.KINDS.values()))
            words = json.loads((output / "words.json").read_text())
            verbs = json.loads((output / "phrasal_verbs.json").read_text())
            self.assertEqual(words["entries"][0]["levels"], ["A1", "C1"])
            self.assertEqual(verbs["entries"][0]["levels"], [])
            self.assertEqual(verbs["entries"][0]["parts_of_speech"], ["verb"])
            self.assertIn("без уровня 1", log.getvalue())

    def test_fails_on_repeated_continuation(self):
        with self.assertRaises(importer.ImportFailure):
            list(importer.paginated(lambda _: {"continue": {"continue": "-||"}}, {}, "pages"))
