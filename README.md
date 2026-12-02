# Dhivehi Speller for Microsoft Office

**A free Dhivehi (Thaana) spell checker for Word, PowerPoint and Outlook on Windows.** Red squiggles as you type, suggestions on right-click, and it follows the Dhivehi Academy spelling rules. Everything runs on your PC, with no internet needed.

![Dhivehi text in Word with red squiggles under misspelled words](docs/img/squiggles.png)

![Right-click menu in Word with Dhivehi suggestions, Add to Dictionary and Ignore All](docs/img/right-click.png)

## Features

- **Red squiggles as you type**: Word's own underline, in Thaana text.
- **Right-click suggestions**: up to three, best first. Also *Ignore All* and *Add to Dictionary*.
- **F7**: check the whole document (**Review > Spelling & Grammar**).
- **Dhivehi Academy rules**: dotted letters, word division, official month spellings and more. See [docs/RULES.md](docs/RULES.md).
- **Works offline**: the dictionary is part of the program. Nothing you type leaves your PC.
- **Fixes "Do not check spelling"**: many Dhivehi documents have this mark, which stops all checking. A small Word add-in clears it on Thaana text.
- **Updates itself**, with signed updates (see [Updates](#updates)).

## Where it works

| App | Support |
|---|---|
| **Word** | Yes: squiggles, right-click, F7 |
| **PowerPoint** | Yes: squiggles, right-click |
| **Outlook (classic)** | Yes: squiggles, right-click (it uses Word's editor) |
| **Excel** | F7 only (Excel has no as-you-type checking for any language) |
| **New Outlook for Windows** | No. It uses Microsoft's online editor, which has no Dhivehi and does not accept other spell checkers. |
| **Edge, Chrome, other browsers, Teams** | No. They use their own spell checkers, not Office's. |

## Requirements

- Windows 10 or Windows 11, 64-bit. Windows 11 on Arm (Snapdragon PCs) too: use the `-arm64` installers.
- **64-bit** Microsoft Office or Microsoft 365 (Office 2016 or newer). 32-bit Office is not supported yet. To check: in Word, **File > Account > About Word** shows "64-bit".

## Install

1. Open the [latest release](https://github.com/alee-ibrahim/dhivehi-speller-office/releases/latest).
2. Under **Assets**, download **`dhivehi-speller-office-<version>-user.msi`** (just for you, no administrator needed).
3. Close Word, double-click the file and follow the steps.
4. Start Word.

Windows may say the publisher is unknown, because the installer is not signed with a paid certificate. Continue only if you downloaded it from the release page above.

IT administrators: use the `-machine.msi` and see [docs/INSTALL.md](docs/INSTALL.md) for silent install, GPO and Intune.

## How to use

1. Type or paste Dhivehi text in Word.
2. Make sure the text's language is **Divehi**: select it, then **Review > Language > Set Proofing Language > Divehi (Maldives)**. The Divehi keyboard usually sets this for you, and the add-in also tags Thaana text as Divehi when a document opens.
3. Misspelled words get a red squiggle. **Right-click** one, point to **Spelling**, and pick the right word.
4. Press **F7** to go through the whole document.
5. A correct word that is flagged? Right-click it and choose **Add to Dictionary** (or **Ignore All** for this document).

## Troubleshooting

**No red squiggles.**
1. Restart Word fully (check Task Manager for a leftover `WINWORD.EXE`). The speller is loaded when Word starts, also after an update.
2. Check the language of the text is **Divehi** (the status bar at the bottom of Word shows it; click it to change).
3. Check **File > Options > Proofing**: *Check spelling as you type* must be on, and *Hide spelling errors in this document* must be off (the add-in switches that off for you when a document opens).
4. Check the add-in is enabled: **File > Options > Add-ins**, set **Manage** to *COM Add-ins*, click **Go**, and make sure **Dhivehi Speller** is ticked. If it is missing, check **Manage: Disabled Items** and enable it there.
5. Is the text marked **Do not check spelling**? That mark makes Word skip the text. The add-in removes it from Thaana text when the document opens (not in read-only or protected documents). If you opened the document before installing, close and reopen it. To do it by hand: select the text, **Review > Language > Set Proofing Language**, and clear **Do not check spelling**.
6. Is the document in **Protected View** (downloaded or from email)? Click **Enable Editing**, then reopen if needed.

**It flags a word that is correct.** Use **Add to Dictionary**. Please also report it as an [issue](https://github.com/alee-ibrahim/dhivehi-speller-office/issues) so it can be added for everyone.

**Squiggles in Word but not in PowerPoint or Outlook.** Set the text's language to Divehi in that app too. Only classic Outlook is supported.

**Your organisation installed it and it does not work.** Sign out and back in once (for users who were not logged on at install time, registration happens at the next logon), then restart Word. If it still fails, ask your IT team to check [docs/INSTALL.md](docs/INSTALL.md#troubleshooting-for-it).

## Updates

The speller checks GitHub once a day and installs newer releases by itself. Each update is signed and checked before it is installed; an update that fails the check is thrown away. Word is never closed: the new version starts the next time you start Word.

IT can turn updates off or use an internal mirror: see [docs/INSTALL.md](docs/INSTALL.md#auto-update).

## Privacy

- Spell checking runs fully on your PC. Your text is never sent anywhere.
- The only network traffic is the daily update check, which contacts GitHub Releases (`github.com`) and downloads public files. It sends no document text and no personal data.
- Your own words (*Add to Dictionary*) stay in Word's own dictionary on your PC.

## Uninstall

**Settings > Apps > Installed apps > Dhivehi Speller > Uninstall.** This removes the speller, the add-in and the update task. See [docs/INSTALL.md](docs/INSTALL.md#uninstall-and-rollback) for details.

## For administrators and developers

- [docs/INSTALL.md](docs/INSTALL.md): per-user and machine install, silent install, GPO, Intune, word-list policy, updates, signature check, uninstall.
- [docs/ADVANCED.md](docs/ADVANCED.md): how it plugs into Office, the add-in, building from source, the release process.
- [docs/RULES.md](docs/RULES.md): which Dhivehi Academy rules are checked and which are not.
- [SOURCES.md](SOURCES.md): where every interface detail comes from.

## Licence and credits

MIT licence, see [LICENSE](LICENSE).

The word data comes from [dhivehi-rules](https://github.com/alee-ibrahim/dhivehi-rules) (MIT): the headwords of *Radheef*, the Dhivehi Academy dictionary, corpus word counts, and the Academy's spelling rules. See [data/NOTICE.md](data/NOTICE.md).

This is an unofficial project. It is not affiliated with, endorsed by or supported by Microsoft or the Dhivehi Academy. Microsoft, Word, Excel, PowerPoint, Outlook and Windows are trademarks of Microsoft. The speller interface was implemented from public sources only; see [SOURCES.md](SOURCES.md).
