# dhivehi-speller-office

Dhivehi (Thaana) spell-checking in Microsoft Office for Windows: red
squiggles as you type, right-click suggestions, F7, Ignore All and Add to
Dictionary, for text tagged **Divehi** (`dv-MV`, LCID 1125).

It is a native Office speller DLL (`dvspell64.dll`) with the dictionary built
in. No cloud service, no runtime to install. Office shares spellers across its
apps, so the same install works in:

- **Word**: as you type, right-click, F7.
- **PowerPoint** and **classic Outlook** (it uses Word's editor): as you type and right-click.
- **Excel**: Review -> Spelling (F7) only; Excel has no as-you-type checking for any language.

Browsers (Edge, Chrome) and the new Outlook for Windows are **not supported**.

The optional add-in described below (fixing *Do not check spelling* marks and
language tags) runs in Word only.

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

## Not supported: browsers, new Outlook, other apps

This is an Office-only speller. Supported: Word, PowerPoint, classic Outlook,
and Excel (F7). **Edge, Chrome, the new Outlook for Windows (`olk.exe`), Teams
and other non-Office apps are not supported.** Microsoft Editor, the new
Outlook's proofing, has no Dhivehi, and Edge/Chrome only check a language this
way through the Windows spell checking API.

`crates/dvspell-winspell` builds `dvspell_winspell.dll`, an experimental Windows
Spell Checking API provider with the same engine. It is **off by default**,
not in the default build folder, and not supported: once any third-party
provider is registered, Windows starts `MsSpellCheckingHost.exe` for every app
that opens the Windows spellchecker, Word included, and where the Defender
attack surface reduction rule "Block all Office applications from creating
child processes" (`D4F940AB-401B-4EFC-AADC-AD5F3C50688A`) is in block mode that
causes an "Action blocked" popup (event 1121, `WINWORD.EXE` ->
`MsSpellCheckingHost.exe`). To try it anyway: `packaginguild.ps1 -WithWinSpell`,
then `install.ps1 -WithWinSpell` (machine) or `install-user.ps1 -WithWinSpell`
(user); `-WithBrowserPolicy` additionally sets the Edge/Chrome `SpellcheckEnabled`
/ `SpellcheckLanguage` (`dv`) policies (`browser-policy.ps1`). The uninstallers
always remove the provider registration (HKLM/HKCU `Spelling\Spellers`) and, from
the recorded marker, only the browser policy values the script added.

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

Requires Windows and **64-bit** Microsoft Office (Microsoft 365 or Office
2016+). 32-bit Office is not supported yet.

Download from the [latest release](https://github.com/alee-ibrahim/dhivehi-speller-office/releases/latest):

- **For every user on the PC** (administrator; GPO software installation,
  Intune or SCCM): `dhivehi-speller-office-<version>-machine.msi`.
  Silent: `msiexec /i dhivehi-speller-office-<version>-machine.msi /qn`.
  It installs to `%ProgramFiles%\Dhivehi Speller` and registers users who are
  logged on straight away and everyone else at their next logon (Active Setup).
- **Just for you, no admin:** `dhivehi-speller-office-<version>-user.msi`.
  It installs to `%LOCALAPPDATA%\Programs\Dhivehi Speller`.

Restart Word. Select Thaana text and set its language to Divehi (Review →
Language). The Divehi keyboard usually does this for you.

Each release goes into its own folder, `<install folder>\<version>\`, next to
the previous one. Word keeps the speller DLL open while it runs, so a release
never overwrites a DLL in use: the registrations are pointed at the new folder
and Word uses it from its next start. Running Office programs are never closed.
The previous version is kept for rollback; older ones are deleted once nothing
has them open.

Extra words that are never flagged:

- `dv-MV.lex` in the install folder: a list for everyone on the PC; kept
  across updates;
- an organisation list kept in one central place (below);
- `%APPDATA%\DhivehiSpeller\user.txt`, per user.

All take one word per line. Word's own Add to Dictionary also works.

The older scripts (`packaging\install.ps1`, `install-user.ps1`) still make a
flat install without updates; the MSI takes such an install over and removes
its files once Word no longer has them open.

## Updates

The install adds a scheduled task, *Dhivehi Speller Update*, that runs
`dvspell-update.exe update` once a day with a random delay of up to four hours
(as SYSTEM for a machine install, as the user for a per-user install; a missed
run starts when the PC is next on). It:

1. downloads `manifest.json` and `manifest.json.minisig` of the latest GitHub
   release;
2. checks the signature with the public key built into the updater
   (`packaging/minisign.pub`, minisign/Ed25519). **Without a valid signature
   nothing is installed**; a manifest for the same or an older version is
   ignored;
3. downloads the release zip and checks its size and SHA-256, and the SHA-256
   of every file in it, against the signed manifest;
4. unpacks it into a new version folder, points the registrations at it, and
   cleans up old versions.

Word data (the word lists in `data/`) lives apart from the program, in
`<install folder>\data\<version>\`, and the speller reads it when Word starts.
A release that changes only `data/` (new words in `data/extra-words.txt`, a
rebuilt word list) reuses the previous program files, so updating it swaps no
DLL at all.

Settings, by policy (`HKLM\SOFTWARE\Policies\Dhivehi Speller`; a per-user
install also reads the HKCU key), all optional:

| Value | Type | Meaning |
|---|---|---|
| `OrgWordList` | REG_SZ | an organisation word list, one word per line: a file path (UNC such as `\server\share\dhivehi-words.txt`) or an `https://` URL. Copied to the PC on each update run (and at install); new words need no release. For a machine install the file must be readable by the computer account. |
| `AutoUpdate` | REG_DWORD | `0` turns updates off (the word list is still synced). |
| `UpdateSource` | REG_SZ | another place for releases: an `https://` base URL or a folder (UNC) holding `manifest.json`, `manifest.json.minisig` and the zip, e.g. an internal mirror. The signature check is the same. |

By hand (as administrator for a machine install):

```
"%ProgramFiles%\Dhivehi Speller\<version>\dvspell-update.exe" update
"%ProgramFiles%\Dhivehi Speller\<version>\dvspell-update.exe" rollback
"%ProgramFiles%\Dhivehi Speller\<version>\dvspell-update.exe" status
```

`HKLM\SOFTWARE\Dhivehi Speller` (per-user: HKCU) records the installed
`Release`, the program and data versions in use and the previous ones; the log
is `update.log` in the install folder. For an Intune detection rule use the MSI
product code or the `Release` value.

## Uninstall

Remove *Dhivehi Speller* in Settings → Apps (or `msiexec /x` the MSI, or remove
it from the GPO). This removes the speller and add-in registrations for every
user profile, Active Setup, the update task, its state in the registry and
every version folder (policies stay; they are the admin's). Files Word still has open are deleted at the next
restart (per-user: at the next logon).

Flat installs made by the old scripts: close Word, then run
`uninstall-user.ps1` or, as administrator, `uninstall.ps1` from the install
folder.

## Releases and signing

`.github/workflows/release.yml` runs on a tag `vN.N.N`: it tests, builds,
writes the zip and `manifest.json`, signs the manifest with minisign and
publishes the zip, manifest, signature and both MSIs as a GitHub Release.

- The **public key** is `packaging/minisign.pub`, built into the updater.
- The **secret key** is never in this repository or in build logs. Its master
  copy is kept in the maintainer's secrets store; the workflow gets it from the
  repository secret `MINISIGN_SECRET_KEY` (the whole minisign secret key file,
  made with `minisign -G -W`), writes it to a temporary file for the one
  `minisign -S` call and deletes it. To set the secret without the key ever
  touching a command line or a file in the working tree, pipe it:
  `<print secret key from your store> | gh secret set MINISIGN_SECRET_KEY -R alee-ibrahim/dhivehi-speller-office`.
- **Rotating the key**: make a new pair, commit the new `minisign.pub` in a
  release signed with the *old* key (installed updaters only trust the key
  they carry), then switch the secret to the new key.
- Data-only release: change only files in `data/` and tag. The workflow sees
  that nothing else changed since the last tag and reuses that release's
  program files.
- A manual run of the workflow (`workflow_dispatch`) makes an unsigned test
  build as a workflow artifact; the updater will not install it.

The MSIs are built with WiX Toolset 7 (`mise.release.toml`), whose binaries
come under the Open Source Maintenance Fee EULA (a fee only for
revenue-generating users); the build passes `-acceptEula wix7`. Sign the MSIs
and binaries with your own code-signing certificate before wide deployment
(AppLocker, WDAC).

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
powershell -File packaging\build.ps1          # -> dist\DhivehiSpeller (flat, script install)
$env:MISE_ENV='release'; pwsh packaging\release.ps1 -Version 1.0.0   # -> dist\release: zip, manifest, MSIs
```

The outputs import only Windows system DLLs. Sign them with your code-signing
certificate before deploying widely, so that AppLocker, WDAC or endpoint
security allow them.

| Crate | Output |
|---|---|
| `crates/dvspell` | the engine (Thaana distance, rules, suggestions), data embedded |
| `crates/dvspell-office` | `dvspell64.dll`, the Office speller |
| `crates/dvspell-update` | `dvspell-update.exe`: install, signed updates, rollback, uninstall (run by the MSI and the update task; hand-declared WinHTTP/CNG, `minisign-verify`) |
| `crates/dvspell-register` | `dvspell-register.exe`: per-user registration (speller + add-in); `--remove`, `--status` |
| `crates/dvspell-winspell` | `dvspell_winspell.dll`, experimental opt-in Windows Spell Checking API provider, not in the default build (hand-declared COM, no dependencies) |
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
