# dhivehi-speller-word

Dhivehi (Thaana) spell-checking in Microsoft Office for Windows: red
squiggles as you type, right-click suggestions, F7, Ignore All and Add to
Dictionary, for text tagged **Divehi** (`dv-MV`, LCID 1125).

It is a native Office speller DLL (`dvspell64.dll`) with the dictionary built
in. No cloud service, no runtime to install. Office shares spellers across its
apps, so the same install works in:

- **Word**: as you type, right-click, F7.
- **PowerPoint** and **Outlook** (Outlook uses Word's editor): as you type and right-click.
- **Excel**: Review → Spelling (F7) only; Excel has no as-you-type checking for any language.

The optional add-in described below (fixing *Do not check spelling* marks and
language tags) runs in Word only. It isn't system-wide: browsers, Teams and other Windows
apps use the separate Windows spell checker.

> Unofficial. Not affiliated with, endorsed by or supported by Microsoft.
> The speller interface was implemented from public sources only; see
> [SOURCES.md](SOURCES.md).

## Text marked "Do not check spelling"

Word skips text marked *Do not check spelling* and documents saved with *Hide
spelling errors*, and many Dhivehi documents carry such marks (often on
headings, or on everything). The installer therefore also adds a small Word
add-in (`dvspell_addin.dll`, a native COM DLL with no runtime dependency, in the
install folder).
On every document Word opens or creates it:

- clears *Do not check spelling* on Thaana text only (Latin and other text keep
  their setting) and tags that text Divehi;
- turns *Hide spelling errors in this document* back off;
- keeps the document unmodified: if it had no unsaved changes, Word still
  sees none, so nothing is written unless the user saves;
- never creates tracked changes, and skips read-only and protected documents.

It takes a few milliseconds on a normal document; the worst case seen, 114
pages all marked *Do not check spelling*, takes about 2 seconds once, on open.

## Outside Word: the Windows spellchecker

`dvspell_winspell.dll` is a Windows Spell Checking API provider for Divehi
(dv-MV, dv), with the same engine. Apps that use the Windows spellchecker get
Dhivehi checking from it:

| App | Status |
|---|---|
| Microsoft Edge | works (red underlines and suggestions in text fields, with Dhivehi in Edge's spellcheck languages) |
| Google Chrome | works the same way: on Windows, Chrome checks a language it has no Hunspell dictionary for with the Windows spellchecker |
| New Outlook for Windows (WebView2) | red underlines, once Dhivehi is one of its spellcheck languages (`outlook-spell.ps1`, below); suggestions see the Microsoft Editor note |
| Other apps built on WebView2 (new Teams) | same engine as Edge; expected to work, not yet verified |
| Notepad, RichEdit and XAML text boxes with spell checking on | use the same Windows API; not yet verified |
| Word | checks Dhivehi with its own speller interface (`dvspell64.dll`); see the Defender note below |

The installer registers it machine-wide (`HKLM`); the per-user install
registers it for the current user (`HKCU`) and gives "ALL APPLICATION
PACKAGES" read access to the folder, because Windows runs spell checker
providers in a sandboxed host process (`MsSpellCheckingHost.exe`).

Any process that opens the Windows spellchecker starts that host as soon as
one third-party provider is registered, whatever the language. Office does
this too (Word loads the Windows spell checking API, for example for its
custom dictionary), although it checks Dhivehi with `dvspell64.dll`. Where
the Microsoft Defender attack surface reduction rule "Block all Office
applications from creating child processes"
(`D4F940AB-401B-4EFC-AADC-AD5F3C50688A`) is in block mode, Defender blocks
that start and shows "Action blocked" (event 1121, `WINWORD.EXE` ->
`C:\Windows\System32\MsSpellCheckingHost.exe`). Word's own spelling, Dhivehi
included, keeps working; only the notification is a nuisance. Windows has no
per-app switch for spell checker providers, so the provider cannot hide from
Office. Either add an ASR exclusion for
`C:\Windows\System32\MsSpellCheckingHost.exe` (per rule, in the same policy
that sets the rule), or leave the Windows provider out on those PCs (Word is
unaffected; Edge and Chrome then do not check Dhivehi).

Edge and Chrome only check Dhivehi when it is one of their spellcheck
languages. The machine installer turns that on for every user with the
browsers' `SpellcheckEnabled` and `SpellcheckLanguage` (`dv`) policies
(`browser-policy.ps1`; `install.ps1 -NoBrowserPolicy` skips it). The language
policy adds Dhivehi to the user's own spellcheck languages; existing policies
are merged, and the uninstaller removes only what the installer added. Where
Group Policy manages these settings, add `dv` to the GPO's "Enable specific
spellcheck languages" list instead. With the per-user install, turn Dhivehi on
in the browser's language settings.

The new Outlook for Windows (`olk.exe`) is not covered by those policies:
WebView2 does not apply Edge policies and has no spellcheck policy of its own.
Its spellcheck languages are in the WebView2 profile's preferences file
(`%LOCALAPPDATA%\Microsoft\Olk\EBWebView\Default\Preferences`).
`outlook-spell.ps1` adds `dv` there (`spellcheck.dictionaries`,
`intl.selected_languages`, `intl.accept_languages`), only while Outlook is
closed, keeping a copy of the file the first time and recording what it added
(`-Remove` undoes only that). Outlook can put its own list back, so both
installers run it at every logon through a `Run` value (`DhivehiSpellerOutlook`,
`HKLM` for the machine install, `HKCU` for the per-user one); the uninstallers
remove it. Outlook's own proofing, Microsoft Editor, owns the spelling card and
right-click menu in the message editor and has no Dhivehi, so it shows "No
suggestions" for the underlined words; no administrator setting is documented
that turns Editor spelling off or hands suggestions to the WebView2 spellchecker.

With several spellcheck languages, Edge and Chrome underline a word only when
every language's speller reports it. So the provider reports words in other
scripts (English, for example) as unknown, without suggestions, and the other
language's speller decides them; numbers, codes, addresses, Arabic quotations
and mixed Thaana/Latin tokens are still accepted. With Dhivehi as the only
language of a Windows spell checking app, Latin words are underlined.

## What it checks

- A word is accepted when it is a corpus form, a Radheef headword, a
  headword plus a suffix chain seen in the corpus (with the sukun/fili change
  and sandhi at the join), two common words written together, a word with
  މި / އެ / ނު in front or a clitic (ތޯ, އޭ, މެ …) after it, or any of these
  with dotted letters written plain. A dotted word whose plain spelling is
  itself a slip of a common word (ޤާނުނު) is flagged, and so is a partly dotted
  spelling (ހައްޤު, ޙައްގު) when a consistently dotted one is far more common;
  both the plain and the dotted spelling are suggested.
- Words the Dhivehi Academy requires to keep their dotted letters (2024 rules:
  Hijri months, Arabic titles, religious terms, Arabic names in official text;
  `data/thikijehi-required.tsv`, built from dhivehi-rules) are flagged when
  written plain, with the official form first: ރަމަޒާން → ރަމަޟާން,
  އިބްރާހީމް → އިބްރާޙީމް. Everything else follows the Academy's default of
  plain letters (ގާނޫނު, ހައްގު stay correct), and a plain spelling that is a
  dictionary word of its own (ސަފަރު "travel", އަމަލު) is never flagged.
- The other word-level Dhivehi Academy rules, each with the correct form first:
  ޘ ޛ ޟ ޡ ޥ ޜ are always written plain, ޜ as ޝ (ޛިކުރު → ޒިކުރު, ޑިވިޜަން →
  ޑިވިޝަން, but ޓެލެވިޜަން → ޓެލެވިޒަން as the book writes it; rule 5, with the
  book's own pairs such as ޥަހުމް → ވަހުމު; where the plain spelling is evidenced,
  not on a name after a title); the thikijehi book's own plain examples (ޤައުމު →
  ގައުމު, ޙަޤީޤަތް → ހަގީގަތް; rule 9), and, by the same rule, any dotted
  spelling whose plain form Radheef lists (as a word or a word plus an ending)
  and which the corpus writes plain at least five times as often (ޢަދަދު →
  އަދަދު, ޢަދަދުތައް → އަދަދުތައް; spellings in common use both ways, such as
  ޤާނޫނު, ޙައްޤު and ޝަރީޢަތް, stay correct); ޚ and ޣ are never dropped (ހިޔާލު → ޚިޔާލު;
  rule 3); ު rather than a sukun on ޢ / ޣ (މަޢްލޫމާތު → މަޢުލޫމާތު; rule 11, where
  that spelling is in use); official month spellings (ޑިސެމްބަރު → ޑިސެންބަރު); the
  particles that always stand apart, ވެސް, ނަމަވެސް, ނަމަ, ފަދަ, ޓަކައި, ފިޔަވައި,
  މެނުވީ, ކަހަލަ, ނުވަތަ, އެކަމަކު, and އެކު after -ާ / -ާއި (އަހަރުވެސް → އަހަރު
  ވެސް, ވާނަމަ → ވާ ނަމަ, ކަމާއެކު → ކަމާ އެކު; word division §6(ށ)); and number
  words written apart (ދެހާސް → ދެ ހާސް, ދެހާސްވަނަ → ދެ ހާސްވަނަ; §5(ށ)). Rules
  that need more than one word or the context (joining split words, a dotted
  atoll code, levels of respect, register, grammar) are left to a grammar checker.
- Rare corpus forms that are one slip from a much more common form are
  treated as typos.
- Suggestions (up to 3) are ranked by an edit distance tuned to the Divehi
  Phonetic keyboard: a Shift slip (ސ/ށ, ހ/ޙ, ަ/ާ …) costs less than a wrong
  vowel sign, which costs less than a neighbouring key or any other letter.
- Numbers, Latin words, Arabic quotations and abbreviations are not flagged.
  Arabic comma/question mark, quotes and brackets around a word are ignored,
  and ZWNJ/ZWJ break words. Names after a title (ރައީސް, މެންބަރު …) are
  flagged only for an obvious slip.

On clean official text it flags about 5 words per 1,000. On planted typos it
catches 96% and offers the right word in the top 3 for 93%. A check takes
about 30 µs per call, and a 114-page document is checked in about one second.

## Install

Requires Windows and **64-bit** Microsoft Word (Microsoft 365 or Office
2016+). 32-bit Office is not supported yet.

Download or build `dist\DhivehiSpeller`, then either:

- **Just for you, no admin:**
  `powershell -ExecutionPolicy Bypass -File install-user.ps1`
  This copies the files to `%LOCALAPPDATA%\Programs\DhivehiSpeller` and
  registers the speller for your user.
- **For every user on the PC, as administrator:**
  `powershell -ExecutionPolicy Bypass -File install.ps1`
  This installs to `%ProgramFiles%\Dhivehi Speller` and registers each user
  at their next logon (Active Setup).

Restart Word. Select Thaana text and set its language to Divehi (Review →
Language). The Divehi keyboard usually does this for you.

Extra words that are never flagged:

- `dv-MV.lex` in the install folder, for a shared list;
- `%APPDATA%\DhivehiSpeller\user.txt`, per user.

Both take one word per line. Word's own Add to Dictionary also works.

## Uninstall

Close Word, then:

- per-user install:
  `powershell -ExecutionPolicy Bypass -File "%LOCALAPPDATA%\Programs\DhivehiSpeller\uninstall-user.ps1"`
- machine install, as administrator:
  `powershell -ExecutionPolicy Bypass -File "%ProgramFiles%\Dhivehi Speller\uninstall.ps1"`

Both remove the registry keys, Word's "disabled item" entries for the speller,
and the files.

## How it plugs into Word

Word loads a third-party speller for a language when
`HKCU\Software\Microsoft\Shared Tools\Proofing Tools\1.0\Override\dv-MV`
names a DLL (`DLL64`) and a lexicon (`LEX64`). Click-to-Run Word ignores the
HKLM copy of this key, so registration is per user; `dvspell-register.exe`
writes it.

The DLL implements the Office speller API (CSAPI v3):

- it never lets a panic cross into Word;
- it validates every pointer and length;
- it is thread-safe;
- it builds the dictionary on a background thread when Word starts (about 0.5 s).

## Build

```powershell
mise install                                  # Rust (see mise.toml); GNU target, no Visual Studio needed
mise exec -- cargo test --release
powershell -File packaging\build.ps1          # -> dist\DhivehiSpeller
```

The outputs import only Windows system DLLs. Sign them with your code-signing
certificate before deploying widely, so that AppLocker, WDAC or endpoint
security allow them.

| Crate | Output |
|---|---|
| `crates/dvspell` | the engine (Thaana distance, rules, suggestions), data embedded |
| `crates/dvspell-office` | `dvspell64.dll`, the Office speller |
| `crates/dvspell-register` | `dvspell-register.exe`: per-user registration (speller + add-in); `--remove`, `--status` |
| `crates/dvspell-winspell` | `dvspell_winspell.dll`, the Windows Spell Checking API provider (hand-declared COM, no dependencies) |
| `crates/dvspell-addin` | `dvspell_addin.dll`, the Word add-in (IDTExtensibility2 + Word application events, hand-declared COM, no dependencies) |
| `crates/dv-speller` | `dv-speller.exe`: backend for Tino Didriksen's office speller bridge (below) |
| `crates/dvspell-tool` | accuracy report on your own text (`eval`), benchmark, direct DLL test |

`dvspell-tool eval a.txt b.txt` plants one seeded typo per paragraph and
reports false positives, recall and suggestion accuracy. Its input is UTF-8
text, one paragraph per line. Set `DVSPELL_EVAL_FILES` (paths separated by
`;`) to make `cargo test` enforce the accuracy floors on that text.

`test/remote/` tests a real Word installation on a separate test PC over
PowerShell remoting: it installs, drives a hidden Word through COM, measures
latency, feeds it hostile input, checks the add-in (`addintest.ps1`),
uninstalls and verifies the undo. `make-test-docs.py` writes .docx files with
marked Thaana for trying the add-in by hand.

## Alternative: Tino Didriksen's bridge

`dv-speller.exe` speaks the line protocol of the hfst-ospell office backend,
so it also works behind Tino Didriksen's office speller bridge
(`office32.dll`/`office64.dll`, from
[TinoDidriksen/spellers](https://github.com/TinoDidriksen/spellers)).

Those DLLs are **not** part of this project, and they are not licensed for
redistribution here. If you want that route, get permission or binaries from
Tino Didriksen. `packaging/fetch-tino-bridge.ps1` downloads them for your own
testing only, and `build.ps1 -WithBridge` lays out that variant.

## Data

The speller bundles two word lists derived from
[dhivehi-rules](https://github.com/alee-ibrahim/dhivehi-rules) (MIT):
Radheef headwords and corpus word-form counts, plus suffix chains mined from
them. No running text or documents are included; see
[data/NOTICE.md](data/NOTICE.md).

## Licence

MIT; see [LICENSE](LICENSE).
