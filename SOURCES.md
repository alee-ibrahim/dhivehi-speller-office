# Where every interface detail comes from

Only public, licence-clean material is used. Nothing here comes from
decompiling or disassembling Word, any Microsoft DLL, or Tino Didriksen's
DLLs. Leaked Windows source trees that mention CSAPI (found on GitHub code
search) were deliberately **not** opened.

## Office speller DLL (`crates/dvspell-office`, CSAPI v3)

| Item | Source |
|---|---|
| `SpellerInit`, `SpellerSetOptions`, `SpellerTerminate`, `SpellerOpenLex`, `SpellerCloseLex`, `SpellerCheck`, `SpellerAddUdr`, `SpellerDelUdr`, `SpellerClearUdr`, `SpellerBuiltinUdr`: signatures | Microsoft StyleCop, MS-PL, `Project/Src/StyleCop/Spelling/SpellChecker.cs` (delegates) — https://github.com/StyleCop/StyleCop/blob/master/Project/Src/StyleCop/Spelling/SpellChecker.cs |
| `PROOFPARAMS` (`VersionApi = 0x03000000`), `PROOFLEXIN`, `PROOFLEXOUT`, `WSIB`, `WSRB`, `SPELLERSUGGESTION` layouts | same file, `NativeMethods` structs (sequential layout; `bool` marshals as 4-byte BOOL; `UIntPtr` = pointer-sized) |
| PTEC major/minor codes, `SpellerCommand` (VerifyBuffer 2, Suggest 3, SuggestMore 4, Wildcard 6, Anagram 7, VerifyBufferAutoReplace 10), `SpellerStatus` order, `ProofLexType`, `SpellerState` | same file, enums |
| Call order init → open lex → check → close → terminate; UDR via `SpellerBuiltinUdr(id, User)` | same file, `Speller` class |
| Names of the other exports Word may look up: `SpellerVersion`, `SpellerSetDllName`, `SpellerGetOptions`, `SpellerAddChangeUdr`, `SpellerGetSizeUdr`, `SpellerGetListUdr` | names only: the export table (PE header, not code) of Tino Didriksen's public `office64.dll`, listed in the 2026-11-28 research report, and the public export list of Windows' `MsSpellCheckingFacility.dll` (github.com/magnusstubman/dll-exports). Their arguments are **not** assumed: the DLL logs the raw register arguments Word passes to *our* DLL (trace mode) and answers "no error" without writing anything. |
| Registry: `HKCU\Software\Microsoft\Shared Tools\Proofing Tools\1.0\Override\<tag>` with `DLL`/`DLL64`/`LEX`/`LEX64` | Tino Didriksen, spellers (GPL-3): `msoffice/win/create-hkcu.cpp`, `make_msi.pl`; confirmed on Word 16.0.20625 Click-to-Run by testing (HKLM ignored, HKCU honoured) |
| Active Setup (`HKLM\Software\Microsoft\Active Setup\Installed Components\{GUID}`, `StubPath`, `Version`) | Tino's `speller.wxs`; standard Windows mechanism |

Behaviour Word expects beyond StyleCop (offsets in `WSRB`, how suggestions
are read, what `SpellerVersion` must return) is established by observing
Word's calls into our own DLL with `trace.on` (see `test/remote/`), and
recorded below.

### Observations log

Word 16.0.20625 (Microsoft 365 Click-to-Run, x64), 2026-11-28, trace of one test run:

- Called: `SpellerVersion` (once, before init; one pointer argument to a ~48-byte
  struct; Word works when we return 0 and write nothing), `SpellerInit`
  (api 0x03000000), `SpellerOpenLex` (main lex = our LEX64 path, lxt 4,
  lid 0x0465; then the exclusion list `ExcludeDictionary0465.lex` lxt 3 and
  user dictionaries `CUSTOM.DIC` / `RoamingCustom.dic` lxt 2, lid 0xFFFF),
  `SpellerSetOptions(id, 0, 0x20447)` followed every time by
  `SpellerGetOptions(id, 0, out*)` (we now write back the value set),
  `SpellerBuiltinUdr` for lxt 2/0/1 followed by `SpellerClearUdr`,
  `SpellerCheck` cmd 2 (VerifyBuffer) and cmd 3 (Suggest, cszAlloc 20,
  cchAlloc 512), `SpellerCloseLex`.
- Not called in these tests: `SpellerSetDllName`, `SpellerAddChangeUdr`,
  `SpellerGetSizeUdr`, `SpellerGetListUdr`, `SpellerAddUdr`, `SpellerDelUdr`,
  `SpellerTerminate` (Word was quit, not asked to unload).
- `WSRB.ichError` is an absolute offset into `WSIB.pwsz`; suggestions as
  NUL-separated strings plus `prgsugg` entries are shown by Word in order.
- `ClearUdr` comes after the main OpenLex, so main-lex words are kept in a
  separate set that ClearUdr does not touch; the exclusion list (lxt 3) is not
  loaded as accepted words.

## Word add-in (`crates/dvspell-addin`)

| Item | Source |
|---|---|
| COM add-in model: `IDTExtensibility2` (IID `B65AD801-ABAF-11D0-BB8B-00A0C90F2744`; OnConnection, OnDisconnection, OnAddInsUpdate, OnStartupComplete, OnBeginShutdown), registration under `Software\Microsoft\Office\Word\Addins\<ProgId>` with `LoadBehavior` | Microsoft Learn documentation of `Extensibility.IDTExtensibility2` and of Office COM add-in registration |
| Word application events: `ApplicationEvents4` (IID `00020A01-0000-0000-C000-000000000046`), DISPIDs DocumentChange 3, DocumentOpen 4, DocumentBeforeClose 6, NewDocument 9 | the public Word object model reference and the Word primary interop assembly's published metadata; checked against Word 16.0.20625 (the events arrive) |
| `IUnknown`, `IDispatch`, `IClassFactory`, `IConnectionPointContainer`, `IConnectionPoint`, `VARIANT`, `DISPPARAMS` layouts | the public Windows SDK documentation |
| Word object model calls (Document.Saved / ReadOnly / ProtectionType / TrackRevisions / ShowSpellingErrors / StoryRanges, Range.NoProofing / LanguageIDOther / Duplicate / SetRange, Application.UndoRecord / ScreenUpdating) | Microsoft Learn, Word VBA object model reference |

## Windows spell checker provider (`crates/dvspell-winspell`)

| Item | Source |
|---|---|
| `ISpellCheckProviderFactory`, `ISpellCheckProvider`, `IComprehensiveSpellCheckProvider`, `ISpellingError`, `IEnumSpellingError` (IIDs, method order, `CORRECTIVE_ACTION`, `WORDLIST_TYPE`), and the client side `ISpellCheckerFactory` / `ISpellChecker` used by the test harness | the public Windows SDK metadata, as generated into the `windows` crate (`Win32::Globalization`) |
| Registration (`SOFTWARE\Classes\CLSID\{clsid}` with name, `AppId`, `Version`, `InprocServer32` ThreadingModel Both; `SOFTWARE\Microsoft\Spelling\Spellers\<id>` with `CLSID`; HKLM or HKCU), files readable by ALL APPLICATION PACKAGES | Microsoft Learn, "About the Spell Checking API", and the `currentuser.reg` / `localmachine.reg` files of Microsoft's SpellCheckerProvider sample (Windows-classic-samples) |
| Out-of-process hosting in `MsSpellCheckingHost.exe` | observed with the provider's own trace (`trace.on`) |

## Helper exe (`crates/dv-speller`, Tino's bridge protocol)

| Item | Source |
|---|---|
| Line protocol (`@@ hfst-ospell-office is alive`, `<N> <word>`, `*` / `#` / `&\t…` / `!`, `$$x n` options, `nuvviDspeller`), punctuation trimming with the trimmed text put back on suggestions | hfst-ospell `office.cc`, Apache-2.0 — https://github.com/hfst/hfst-ospell/blob/master/office.cc |
| Bridge layout (`speller.ini` `LOCALES`/`ENGINE`, `backend\` folder) | TinoDidriksen/spellers `impls/*.ini`, `make_msi.pl`; tested with Word |
| What Word actually sends (multi-word spans, punctuation attached, numbers, ZWNJ/ZWJ as breaks) | a logging stub backend behind the bridge, Word 16.0.20625, 2026-11-28 |

## Speller logic and data

| Item | Source |
|---|---|
| Rules, tuning constants, Thaana keyboard distance, eval (seeded typo model) | the author's own TypeScript speller, ported line for line; the port was checked against it on 35,773 words and 1,218 paragraphs with zero differences in decisions, suggestions and distances |
| `data/thaana-vocab.tsv.gz`, `data/dv-speller.json.gz` | derived from dhivehi-rules (MIT); see `data/NOTICE.md` |
