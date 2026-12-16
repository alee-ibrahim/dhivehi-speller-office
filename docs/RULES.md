# What the speller checks

Back to the [README](../README.md). The word data and the Dhivehi Academy rule tables come from [dhivehi-rules](https://github.com/alee-ibrahim/dhivehi-rules) (MIT).

The speller checks **one word at a time**. It follows the Dhivehi Academy's rules wherever a rule can be decided from the word alone, and stays quiet where it cannot.

## When a word is accepted

A word is correct if it is:

- a word form seen in the Dhivehi corpus, or a headword of the Radheef dictionary;
- a headword plus an ending (suffix chain) seen in the corpus, with the sukun/fili change and sandhi at the join;
- two common words written together;
- a word with the prefixes މި / އެ / ނު, or a clitic after it (ތޯ, އޭ, މެ and so on);
- any of the above written with plain letters instead of dotted ones (see below);
- in the organisation word list, in your own list, or in Word's custom dictionary.

Rare forms that are one slip away from a much more common form are treated as typos.

## Radheef wins

A headword of Radheef, the Dhivehi Academy dictionary, is **never flagged**. No Academy rule below and no typo test overrides it, so dotted Radheef words (ޤައުމު, ޙަޤީޤަތް, ހަދީޘް) and spellings Radheef lists (އައްޑިހަ, ފަސްސަތޭކަ) stay correct.

The same goes for a headword with an ending (ޤައުމަށް, ހަދީޘްތައް, އައްޑިހަވަނަ). There are two exceptions:

- A particle that stands apart, written joined onto a headword, is still flagged (އަހަރުވެސް becomes އަހަރު ވެސް). These are two words, not a headword with an ending.
- A form never seen in written Dhivehi that is one slip from a very common word is still treated as a typo (ބަނުންވަނީ becomes ބޭނުންވަނީ).

The rules below apply only to words that are not in Radheef.

Not flagged: numbers, Latin (English) words, Arabic quotations and abbreviations. Quotes, brackets and the Arabic comma and question mark around a word are ignored. ZWNJ and ZWJ break words. A name after a title (ރައީސް, މެންބަރު and so on) is flagged only for an obvious slip.

## Academy rules that are checked

Each flagged word comes with the correct form first.

**Dotted letters (thikijehi), 2024 rules**

- Words the Academy requires to keep dotted letters (Hijri months, Arabic titles, religious terms, Arabic names in official text) are flagged when written plain: ރަމަޒާން becomes ރަމަޟާން, އިބްރާހީމް becomes އިބްރާޙީމް. 343 such words are listed.
- Everything else follows the Academy default of **plain letters**: ގާނޫނު and ހައްގު stay correct, and a plain word that is a real word of its own (ސަފަރު "travel", އަމަލު) is never flagged.
- The letters ޘ ޛ ޟ ޡ ޥ ޜ are always written plain, and ޜ as ޝ (ޛިކުރު becomes ޒިކުރު, ޑިވިޜަން becomes ޑިވިޝަން), using the book's own pairs (rule 5). This applies only where the plain spelling is in use, and not to a name after a title.
- The book's own plain examples (rule 9): ޤަވާޢިދު becomes ގަވާއިދު, އަޞްލު becomes އަސްލު (ޤައުމު and ޙަޤީޤަތް, which Radheef lists dotted, stay correct). By the same rule, a dotted spelling is flagged when Radheef lists the plain form and the corpus writes it plain at least five times as often (ޢަދަދު becomes އަދަދު). Spellings in common use both ways (ޤާނޫނު, ޙައްޤު, ޝަރީޢަތް) stay correct.
- ޚ and ޣ are never dropped (ހިޔާލު becomes ޚިޔާލު; rule 3).
- ު rather than a sukun on ޢ / ޣ, where that spelling is in use (މަޢްލޫމާތު becomes މަޢުލޫމާތު; rule 11).
- A dotted word whose plain spelling is itself a slip of a common word (ޤާނުނު) is flagged; so is a partly dotted spelling (ހައްޤު, ޙައްގު) when a consistently dotted one is far more common. Both the plain and the dotted spelling are suggested.

**Word division and months, 2024 rules**

- Official month spellings (ޑިސެމްބަރު becomes ޑިސެންބަރު).
- Particles that always stand apart: ވެސް, ނަމަވެސް, ނަމަ, ފަދަ, ޓަކައި, ފިޔަވައި, މެނުވީ, ކަހަލަ, ނުވަތަ, އެކަމަކު, and އެކު after -ާ / -ާއި (އަހަރުވެސް becomes އަހަރު ވެސް, ވާނަމަ becomes ވާ ނަމަ, ކަމާއެކު becomes ކަމާ އެކު; word division §6(ށ)).
- Number words written apart (ދެހާސް becomes ދެ ހާސް; §5(ށ)).
- House number spelling (not an Academy rule): 200 is ދުއިސައްތަ (not ދުވިސައްތަ), with endings and ވަނަ too. For 80, Radheef lists both އަށްޑިހަ and އައްޑިހަ, so both are correct.

**Typing slips**

Suggestions (up to three) are ranked by an edit distance tuned to the Divehi Phonetic keyboard: a Shift slip (ސ/ށ, ހ/ޙ, ަ/ާ and so on) costs less than a wrong vowel sign, which costs less than a neighbouring key or any other letter.

## What is not checked

Rules that need more than one word, or the context, are left to a grammar checker:

- joining words that were split apart;
- a dotted atoll code;
- levels of respect and register;
- grammar, agreement and sentence structure;
- meaning: a correctly spelled but wrong word is not flagged.

It is a spell checker, not a proofreader. Use the Add to Dictionary command (or ask your IT team for the [organisation word list](INSTALL.md#organisation-word-list)) for names and terms it does not know.

## Accuracy

On clean official text it flags about 5 words per 1,000. On planted typos it catches 96% and offers the right word in the top three for 93%. These are measurements on Academy-style text; your documents will differ, and false alarms on names and specialist terms are expected.

Found a wrong flag or a missed rule? Please open an [issue](https://github.com/alee-ibrahim/dhivehi-speller-office/issues) with the word.
