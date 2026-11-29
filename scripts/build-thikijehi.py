"""Builds, from the dhivehi-rules data, data/thikijehi-required.tsv (words the
Dhivehi Academy requires to be written WITH dotted letters) and data/dba-spelling.tsv
(the book's named plain examples and the official month spellings).

    python scripts/build-thikijehi.py <path-to-dhivehi-rules>

Sources (dhivehi-rules, MIT):
  rules/dba_thikijehi_rules.json   required_thikijehi (Hijri months, Arabic titles and
                                   positions, names of Allah, religious phrases, Arabic
                                   personal names), homographs_keep_dots,
                                   exceptions_write_arabic.titles_before_names
  rules/calendar.json              hijri_months[].official
  rules/protected_names.json       Arabic personal names as written in official text

Output: one word per line, `<dotted word>\t<category>`. Phrases are split into
words; punctuation is stripped; only words with a letter that folds to a plain
one (ޙ ޤ ޢ ޞ ޠ ޘ ޛ ޟ ޡ ޥ ޜ) are kept, since only those have a plain misspelling.
The speller decides at load time which plain spellings to flag (never one that
is a dictionary word in its own right).
"""
import json
import re
import sys
from pathlib import Path

FOLDS = set("ޘޛޟޡޥޜޤޞޙޢޠ")
THAANA_WORD = re.compile(r"[ހ-ޱ]+")


def words(s: str) -> list[str]:
    return THAANA_WORD.findall(s)


def main() -> None:
    root = Path(sys.argv[1])
    rules = json.loads((root / "rules/dba_thikijehi_rules.json").read_text(encoding="utf-8"))
    cal = json.loads((root / "rules/calendar.json").read_text(encoding="utf-8"))
    names = json.loads((root / "rules/protected_names.json").read_text(encoding="utf-8"))
    req = rules["required_thikijehi"]
    out: dict[str, str] = {}

    def add(items, cat):
        for item in items:
            for w in words(item):
                if any(c in FOLDS for c in w):
                    out.setdefault(w, cat)

    add([m["official"] for m in cal["hijri_months"]] + req["hijri_months"], "hijri-month")
    add(req["arabic_titles_positions"], "title")
    add(rules["exceptions_write_arabic"]["titles_before_names"], "title")
    add(req["names_of_allah_99"] + req["religious_phrases_preserve"], "religious")
    add(req["arabic_personal_names_in_official_text"], "name")
    add(names, "name")
    add(rules["homographs_keep_dots"]["words"] + [h["dotted"] for h in req["homograph_disambiguation"]], "meaning-pair")

    dst = Path(__file__).resolve().parent.parent / "data" / "thikijehi-required.tsv"
    lines = [f"{w}\t{c}" for w, c in sorted(out.items())]
    dst.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(lines)} words -> {dst}")

    # Other word-level spelling rules (data/dba-spelling.tsv): `<kind>\t<from>\t<to>`.
    rows = []
    # Rule 9: the words the thikijehi book itself names as written plain.
    ex = rules["radheef_prefers_plain_examples"]
    named = {dotted: plain for plain, dotted in ex.items() if not plain.startswith("_")}
    # The book lists these four plain only; their dotted spellings as in dhivehi_rules.dba_rules.
    named.update({"ޤަވާޢިދު": "ގަވާއިދު", "ޙާޞިލު": "ހާސިލު", "މަޤްޞަދު": "މަގުސަދު", "ތަޙުޤީޤު": "ތަހުގީގު"})
    rows += [("reduce-named", d, p) for d, p in sorted(named.items())]
    # Official month spellings (Gazette 2013): non-standard variant -> official.
    # Left out: މެއި, which is also the Dhivehi word "heart, chest".
    for m in cal["gregorian_months"]:
        for v in m.get("non_standard_variants", []):
            if v["form"] != "މެއި":
                rows.append(("month", v["form"], m["official"]))
    dst2 = dst.parent / "dba-spelling.tsv"
    dst2.write_text("\n".join("\t".join(r) for r in rows) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(rows)} rows -> {dst2}")


if __name__ == "__main__":
    main()
