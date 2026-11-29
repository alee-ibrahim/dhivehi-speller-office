"""Builds, from the dhivehi-rules data, data/thikijehi-required.tsv (words the
Dhivehi Academy requires to be written WITH dotted letters) and data/dba-spelling.tsv
(the other word-level rules: rule 5's table and example pairs, the book's named
plain examples, the official month spellings, the particles that stand apart and
the number words, `<kind>\t<from>\t<to>`).

    python scripts/build-thikijehi.py <path-to-dhivehi-rules>

Sources (dhivehi-rules, MIT):
  rules/dba_thikijehi_rules.json   required_thikijehi (Hijri months, Arabic titles and
                                   positions, names of Allah, religious phrases, Arabic
                                   personal names), homographs_keep_dots,
                                   exceptions_write_arabic.titles_before_names
  rules/calendar.json              hijri_months[].official
  rules/protected_names.json       Arabic personal names as written in official text
  dhivehi_rules/dba_rules.py       NON_ATTACHING, the number words, the ޜ-as-ޒ stems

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
    sys.path.insert(0, str(root))
    from dhivehi_rules import dba_rules as dba  # the checker's own particle and number lists

    rules =json.loads((root / "rules/dba_thikijehi_rules.json").read_text(encoding="utf-8"))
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
    # Rule 8: ވަޞީލަތް is a different word from ވަސީލަތް and keeps its dots.
    add([w for w in rules["rule_8_no_extra_dots"]["examples"] if any(c in FOLDS for c in w)], "meaning-pair")

    dst = Path(__file__).resolve().parent.parent / "data" / "thikijehi-required.tsv"
    lines = [f"{w}\t{c}" for w, c in sorted(out.items())]
    dst.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(lines)} words -> {dst}")

    # Other word-level spelling rules (data/dba-spelling.tsv): `<kind>\t<from>\t<to>`.
    rows = []
    # Rule 5's substitution table: dotted letter -> the plain letter it is written as.
    table = rules["reduce_to_plain"]
    rows += [("fold5", d, p) for d, p in table.items() if not d.startswith("_")]
    # ... and the words in which the book writes ޜ as ޒ, not the default ޝ (ޓެލެވިޜ- -> ޓެލެވިޒ-).
    rows += [("zhe-z", stem, stem[:-1] + "ޒ") for stem in dba._zhe_as_z()]
    # Rule 5's own example pairs, exactly as the book gives them (ޥަހުމް -> ވަހުމު).
    rows += [("plain-named-5", p["dotted"], p["plain"]) for p in rules["rule_5_examples"]["pairs"]]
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
    # Word division 2024 §6(ށ): particles that always stand apart; އެކު only after
    # the comitative -ާ / -ާއި (ކަމާއެކު -> ކަމާ އެކު).
    rows += [("particle-apart", p, "") for p in dba.NON_ATTACHING if p != "އެކު"]
    rows += [("particle-after-comitative", "އެކު", e) for e in dba._COMITATIVE]
    # §5(ށ): every number word apart. A count word glued to a scale word is split
    # (ދެހާސް -> ދެ ހާސް); single-word numbers stay whole.
    rows += [("number-count", w, "") for w in dba._COUNT_WORDS]
    rows += [("number-scale", w, "") for w in dba._SCALE_WORDS]
    dst2 = dst.parent / "dba-spelling.tsv"
    dst2.write_text("\n".join("\t".join(r) for r in rows) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(rows)} rows -> {dst2}")


if __name__ == "__main__":
    main()
