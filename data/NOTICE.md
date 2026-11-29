# Bundled data: provenance and licence

All files are word lists. No running text, definitions or documents are included.

| File | Contents | Derived from |
|---|---|---|
| `thaana-vocab.tsv.gz` | 497,044 Thaana word forms with corpus counts (forms seen at least 5 times), filtered to well-formed Thaana | `lexicon/corpus_vocab.tsv` of [dhivehi-rules](https://github.com/alee-ibrahim/dhivehi-rules) |
| `thikijehi-required.tsv` | 343 words the Dhivehi Academy requires to keep their dotted letters, with a category (hijri-month, title, religious, name, meaning-pair) | `rules/dba_thikijehi_rules.json`, `rules/calendar.json` and `rules/protected_names.json` of dhivehi-rules, via `scripts/build-thikijehi.py` |
| `dba-spelling.tsv` | the thikijehi rule 5 table and example pairs, the book's named plain examples (rule 9), the official month spellings with their non-standard variants, the particles that stand apart and the number words (word division 2024 §6(ށ), §5(ށ)) | `rules/dba_thikijehi_rules.json`, `rules/calendar.json` and `dhivehi_rules/dba_rules.py` of dhivehi-rules, via `scripts/build-thikijehi.py` |
| `dv-speller.json.gz` | `heads`: 36,626 dictionary headwords; `tails`: 533 suffix chains, each seen after at least 50 different headwords in the corpus; `suspects`: 19,145 rare corpus forms one cheap edit from a form 40-600x as common (treated as typos) | `lexicon/radheef_headwords.txt` (headwords of ދިވެހިބަހުގެ ރަދީފު, the Dhivehi Academy dictionary; see that repository's `lexicon/PROVENANCE.md`) and `lexicon/corpus_vocab.tsv` of dhivehi-rules |

dhivehi-rules is released under the MIT License:

```
MIT License

Copyright (c) 2026 Alee Ibrahim

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
