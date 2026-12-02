# Advanced: how it works, building, releasing

Technical notes for developers and curious administrators. Back to the [README](../README.md). Install and deployment are in [INSTALL.md](INSTALL.md).

## How it plugs into Office

Word loads a third-party speller for a language when
`HKCU\Software\Microsoft\Shared Tools\Proofing Tools\1.0\Override\dv-MV`
names a DLL (`DLL64`) and a lexicon (`LEX64`): the *Proofing Tools Override*. Click-to-Run Word ignores the HKLM copy of this key, so the registration is per user. The machine install therefore registers every user profile itself (loaded profiles at install time, others through Windows Active Setup at their next logon, which runs `dvspell-register.exe`).

The DLL, `dvspell64.dll`, implements the Office speller API (CSAPI v3). Office shares spellers across its apps, so Word, PowerPoint, classic Outlook and Excel (F7) all use it.

- it never lets a panic cross into Word;
- it validates every pointer and length;
- it is thread-safe;
- it builds the dictionary on a background thread when Word starts (about 0.5 s);
- it has no cloud service and no runtime dependency; it imports only Windows system DLLs.

`LEX64` points to `dv-MV.lex` in the install root: the optional word list for everyone on the PC.

Where every interface detail comes from is recorded in [SOURCES.md](../SOURCES.md).

### Install layout

Created by `dvspell-update.exe` (machine: `%ProgramFiles%\Dhivehi Speller`, per-user: `%LOCALAPPDATA%\Programs\Dhivehi Speller`):

```text
<root>\<version>\        program files of one release, side by side
<root>\data\<version>\   word data of one release; <root>\data\current names the one in use
<root>\dv-MV.lex         organisation word list (kept across updates)
<root>\org-words.txt     copy of the central list (policy OrgWordList)
<root>\setup\            the MSI's own files (updater, release zip, manifest)
<root>\update.log
```

Word keeps the speller DLL open while it runs, so a release never overwrites a DLL in use: the registrations are pointed at the new version folder and Word uses it from its next start. The previous version is kept for rollback; older ones are deleted once nothing has them open. The word data (`data/`) lives apart from the program: a data-only release swaps no DLL.

### The MSIs

Both are built from [`packaging/wix/Product.wxs`](../packaging/wix/Product.wxs) with WiX 7, once per scope. The MSI owns only `<root>\setup\`. A custom action runs `dvspell-update.exe install` (machine: as LocalSystem; user: as the user), which verifies and unpacks the release zip, registers everything and creates the update task. Uninstall runs `dvspell-update.exe uninstall` first, which removes all of that. Every release is a major upgrade of the previous one.

## The Word add-in

`dvspell_addin.dll` is a native COM add-in (`IDTExtensibility2` plus Word application events, hand-declared COM, no dependencies), registered as `DhivehiSpeller.Connect`. Word never asks a speller about text marked *Do not check spelling*, and hides all squiggles in a document saved with *Hide spelling errors*, and many Dhivehi documents have such marks. On every document Word opens or creates, the add-in:

- clears *Do not check spelling* on Thaana text only (Latin and other text keep their setting) and tags that text Divehi (LCID 1125);
- turns *Hide spelling errors in this document* back off;
- keeps the document unmodified: if it had no unsaved changes, Word still sees none, so nothing is written unless the user saves;
- never creates tracked changes (Track Changes is paused and restored) and skips read-only and protected documents (Protected View documents raise no open event).

It takes a few milliseconds on a normal document. The worst case seen, 114 pages all marked *Do not check spelling*, takes about 2 seconds once, on open. It runs in Word only.

## Not supported: browsers, new Outlook, other apps

This is an Office-only speller. Microsoft Editor, which the new Outlook uses, has no Dhivehi. Edge and Chrome check a language through the Windows spell checking API only.

### Opt-in Windows spell checker provider (experimental)

`crates/dvspell-winspell` builds `dvspell_winspell.dll`, a Windows Spell Checking API provider with the same engine. It is **off by default**, not in the default build folder, and not supported.

The reason: once any third-party provider is registered, Windows starts `MsSpellCheckingHost.exe` for every app that opens the Windows spell checker, Word included. Where the Defender attack surface reduction rule *Block all Office applications from creating child processes* (`D4F940AB-401B-4EFC-AADC-AD5F3C50688A`) is in block mode, that causes an "Action blocked" popup (event 1121, `WINWORD.EXE` to `MsSpellCheckingHost.exe`).

To try it anyway, use the script installs, which the MSIs do not replace:

```powershell
powershell -File packaging\build.ps1 -WithWinSpell        # builds dist\DhivehiSpeller with the provider
.\install.ps1 -WithWinSpell                               # machine, from the dist folder, as administrator
.\install-user.ps1 -WithWinSpell                          # or just this user
```

`-WithBrowserPolicy` (machine install script) additionally sets the Edge and Chrome `SpellcheckEnabled` / `SpellcheckLanguage` (`dv`) policies (`browser-policy.ps1`). The uninstallers always remove the provider registration (HKLM and HKCU `Spelling\Spellers`) and, from the recorded marker, only the browser policy values the script added. The MSI updater also removes a provider registration that points into its own install folder.

## Build

```powershell
mise install                                  # Rust (see mise.toml); GNU target, no Visual Studio needed
mise exec -- cargo test --release
powershell -File packaging\build.ps1          # -> dist\DhivehiSpeller (flat folder, script install)
$env:MISE_ENV='release'; pwsh packaging\release.ps1 -Version 1.0.0   # -> dist\release: zip, manifest, MSIs
```

`release.ps1` needs `minisign` (from `mise.toml`) and WiX 7 (`mise.release.toml`, used when `MISE_ENV=release`). `-NoMsi` skips the MSIs, `-NoBuild` reuses `target\release`. Without the environment variable `MINISIGN_SECRET_KEY` the manifest is not signed (fine for a test build, but the updater will not install it).

The outputs import only Windows system DLLs. Sign them and the MSIs with your own code-signing certificate before wide deployment, so that AppLocker, WDAC or endpoint security allow them. The WiX 7 binaries come under the Open Source Maintenance Fee EULA (a fee only for revenue-generating users); the build passes `-acceptEula wix7`.

| Crate | Output |
|---|---|
| `crates/dvspell` | the engine (Thaana distance, rules, suggestions), data embedded |
| `crates/dvspell-office` | `dvspell64.dll`, the Office speller |
| `crates/dvspell-update` | `dvspell-update.exe`: install, signed updates, rollback, uninstall (run by the MSI and the update task; hand-declared WinHTTP/CNG, `minisign-verify`) |
| `crates/dvspell-register` | `dvspell-register.exe`: per-user registration (speller and add-in); `--remove`, `--status` |
| `crates/dvspell-winspell` | `dvspell_winspell.dll`, the experimental opt-in Windows provider (hand-declared COM, no dependencies) |
| `crates/dvspell-addin` | `dvspell_addin.dll`, the Word add-in |
| `crates/dv-speller` | `dv-speller.exe`: backend for Tino Didriksen's office speller bridge (below) |
| `crates/dvspell-tool` | accuracy report on your own text (`eval`), benchmark, direct DLL test |

### Accuracy and tests

`dvspell-tool eval a.txt b.txt` plants one seeded typo per paragraph and reports false positives, recall and suggestion accuracy. Its input is UTF-8 text, one paragraph per line. Set `DVSPELL_EVAL_FILES` (paths separated by `;`) to make `cargo test` enforce the accuracy floors on that text.

On clean official text the speller flags about 5 words per 1,000. On planted typos it catches 96% and offers the right word in the top 3 for 93%. A check takes about 30 µs per call, and a 114-page document is checked in about one second.

`test/remote/` tests a real Word installation on a separate test PC over PowerShell remoting: it installs, drives a hidden Word through COM, measures latency, feeds it hostile input, checks the add-in (`addintest.ps1`), uninstalls and verifies the undo. `make-test-docs.py` writes .docx files with marked Thaana for trying the add-in by hand.

Trace mode, for debugging: a file named `trace.on` next to `dvspell64.dll` or `dvspell_addin.dll` logs every call to `%LOCALAPPDATA%\DhivehiSpeller\` (`dvspell-office.log`, `addin.log`); the file's content may name another folder.

### Alternative: Tino Didriksen's bridge

`dv-speller.exe` speaks the line protocol of the hfst-ospell office backend, so it also works behind Tino Didriksen's office speller bridge (`office32.dll` / `office64.dll`, from [TinoDidriksen/spellers](https://github.com/TinoDidriksen/spellers)). Those DLLs are **not** part of this project and are not licensed for redistribution here. `packaging/fetch-tino-bridge.ps1` downloads them for your own testing only, and `packaging\build.ps1 -WithBridge` lays out that variant.

## Release process

[`.github/workflows/release.yml`](../.github/workflows/release.yml) runs on a tag `vN.N.N` on a Windows runner (the outputs are Windows binaries and MSIs). It tests, builds the x64 and ARM64 builds, writes a zip per build and one `manifest.json`, signs the manifest with minisign, and publishes the zips, manifest, signature and the four MSIs as a GitHub Release.

```text
dhivehi-speller-office-<v>.zip                 x64 program files + data\ (what the updater installs)
dhivehi-speller-office-<v>-arm64.zip           ARM64 (Arm64EC) program files + data\
manifest.json                                  version; per build the zip size and SHA-256 and the SHA-256 of every file
manifest.json.minisig                          minisign signature of manifest.json
dhivehi-speller-office-<v>-machine.msi         x64, per-machine
dhivehi-speller-office-<v>-user.msi            x64, per-user
dhivehi-speller-office-<v>-arm64-machine.msi   ARM64, per-machine
dhivehi-speller-office-<v>-arm64-user.msi      ARM64, per-user
```

- **ARM64 build.** Microsoft 365 on Windows on Arm is 64-bit Office running as Arm64EC (its `WINWORD.EXE` is an x64-compatible image with Arm64EC code; Click-to-Run reports `Platform` = `x64`). An Arm64EC process loads x64 and Arm64EC DLLs, but not classic ARM64 ones, so the speller DLL and the add-in are built for the Rust target `arm64ec-pc-windows-msvc` (native speed inside Word); the x64 build also loads there, under emulation. The build is cross-compiled on the x64 Windows runner with Visual Studio's ARM64EC tools and a static C runtime (`.cargo/config.toml`); `release.ps1` checks that every ARM64 file is an Arm64EC image. The MSIs are built with WiX `-arch arm64`.
- **Manifest per build.** The top-level `zip` and `files` describe the x64 build, which is all that updaters before 0.2.0 read; the ARM64 build is in an `"arm64"` section with its own `zip` and `files`. Each updater knows its own build and installs only that one, so an ARM64 install stays ARM64 through updates.

- The **public key** is `packaging/minisign.pub`, built into the updater.
- The **secret key** is never in this repository or in build logs. The workflow reads it from the repository secret `MINISIGN_SECRET_KEY` (the whole unencrypted minisign secret key file, made with `minisign -G -W`), writes it to a temporary file for the one `minisign -S` call, and deletes it. A tag release fails if the secret is missing. To set the secret without the key touching a command line or a file in the working tree, pipe it into `gh secret set MINISIGN_SECRET_KEY -R alee-ibrahim/dhivehi-speller-office`.
- **Rotating the key:** make a new pair, commit the new `minisign.pub` in a release signed with the *old* key (installed updaters only trust the key they carry), then switch the secret to the new key.
- **Data-only release:** change only files in `data/` and tag. The workflow sees that nothing else changed since the last tag (`crates`, `.cargo`, `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `mise.toml`, `packaging/minisign.pub`), checks that the previous release still verifies, and reuses its program files, so the updater swaps no DLL.
- **Test build:** a manual run of the workflow (`workflow_dispatch`, with a version) makes an unsigned build as a workflow artifact. The updater will not install it.
- The CI workflow (`ci.yml`) builds and tests every push and pull request, and keeps an unsigned test package as an artifact.

## Data

The speller bundles word lists derived from [dhivehi-rules](https://github.com/alee-ibrahim/dhivehi-rules) (MIT): Radheef headwords, corpus word-form counts, suffix chains mined from them, and the Academy's spelling-rule tables. No running text or documents are included; see [data/NOTICE.md](../data/NOTICE.md). Extra accepted words that ship with each data release go in `data/extra-words.txt`.
