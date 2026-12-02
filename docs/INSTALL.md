# Install guide

Step by step, for users and for IT administrators. Back to the [README](../README.md).

Contents: [Which installer](#which-installer) · [Per-user install](#per-user-install-no-administrator) · [Machine install](#machine-install-all-users) · [Silent install](#silent-install) · [GPO](#deploy-with-group-policy-software-installation) · [Intune](#deploy-with-intune) · [Word list policy](#organisation-word-list) · [Auto-update](#auto-update) · [Verify a release](#verify-a-release-signature) · [Uninstall and rollback](#uninstall-and-rollback) · [Troubleshooting for IT](#troubleshooting-for-it)

## Which installer

Every [release](https://github.com/alee-ibrahim/dhivehi-speller-office/releases/latest) has two installers per processor type. They all give the same speller and the same add-in.

| File | For | Needs admin | Installs to |
|---|---|---|---|
| `dhivehi-speller-office-<version>-user.msi` | one person | no | `%LOCALAPPDATA%\Programs\Dhivehi Speller` |
| `dhivehi-speller-office-<version>-machine.msi` | every user of the PC; GPO, Intune, SCCM | yes | `%ProgramFiles%\Dhivehi Speller` |
| `dhivehi-speller-office-<version>-arm64-user.msi` | as `-user.msi`, on Windows 11 on Arm | no | as above |
| `dhivehi-speller-office-<version>-arm64-machine.msi` | as `-machine.msi`, on Windows 11 on Arm | yes | as above |

Requirements: Windows 10 or 11 (64-bit) and 64-bit Microsoft Office or Microsoft 365. The speller works in Word, PowerPoint and classic Outlook (as you type), and in Excel with F7 only.

**Windows on Arm** (Snapdragon PCs, `System type: ARM-based processor` in Settings > System > About): use the `-arm64` installers. Microsoft 365 on these PCs is 64-bit and runs as Arm64EC; the ARM64 build is Arm64EC too, so the speller runs natively inside Word. The x64 installers also work there, under emulation, but are slower. In a mixed fleet, pick the MSI by `PROCESSOR_ARCHITECTURE` (`AMD64` or `ARM64`) in `HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment`. Each install updates itself with the build of its own type.

Do not install both on the same PC.

The installers are not signed with a code-signing certificate, so Windows may show an "unknown publisher" prompt, and AppLocker or WDAC may need a rule for the installed files. The update packages inside are signed separately: see [Verify a release](#verify-a-release-signature).

## Per-user install (no administrator)

1. Download `dhivehi-speller-office-<version>-user.msi` from the release page.
2. Close Word.
3. Double-click the file. There are no questions; it installs and finishes.
4. Start Word.

What it does for the current user only: copies the program to `%LOCALAPPDATA%\Programs\Dhivehi Speller\<version>\`, registers the speller and the Word add-in in `HKCU`, and adds a daily update task that runs as you.

Check it: open Settings > Apps > Installed apps; *Dhivehi Speller* is listed. Or run (in PowerShell):

```powershell
& "$env:LOCALAPPDATA\Programs\Dhivehi Speller\setup\dvspell-update.exe" status | Out-Host
```

## Machine install (all users)

1. As administrator, run `dhivehi-speller-office-<version>-machine.msi` (double-click, or see [Silent install](#silent-install)).
2. Start Word. Users who are logged on are registered straight away, so they only need to restart Word. Everyone else is registered at their next logon (Windows Active Setup runs `dvspell-register.exe` once per user and per version).

It installs to `%ProgramFiles%\Dhivehi Speller\<version>\`, registers the add-in for the machine, and adds a daily update task (*Dhivehi Speller Update*) that runs as SYSTEM.

Running Office programs are never closed. The new version is used the next time Word starts.

An older script install (the `install.ps1` / `install-user.ps1` scripts of early builds) is taken over by the MSI: its word list is kept and its files are removed once Word no longer has them open.

## Silent install

```bat
rem machine, as administrator or SYSTEM
msiexec /i "dhivehi-speller-office-0.1.1-machine.msi" /qn /l*v "%TEMP%\dvspell-install.log"

rem per-user, as the user (no administrator)
msiexec /i "dhivehi-speller-office-0.1.1-user.msi" /qn /l*v "%TEMP%\dvspell-install.log"
```

Notes:

- **Do not set `ALLUSERS`.** The scope is built into each package (machine MSI = per-machine, user MSI = per-user), so no property is needed. There are no public properties to set.
- Replace `0.1.1` with the version you downloaded. Use `/qb` instead of `/qn` for a progress bar.
- `/l*v` writes a verbose Windows Installer log. The installer also writes its own log, `update.log`, in the install folder (`%ProgramFiles%\Dhivehi Speller` or `%LOCALAPPDATA%\Programs\Dhivehi Speller`).
- A newer MSI upgrades an older one in place (major upgrade). Installing an older MSI over a newer one is refused by Windows Installer: uninstall first.
- Exit code 0 means success. 1603 means the install failed and was rolled back; the cause is in `update.log` and the `/l*v` log.

## Deploy with Group Policy (Software Installation)

Use the **machine** MSI.

1. Put `dhivehi-speller-office-<version>-machine.msi` on a share that the **Domain Computers** group can read.
2. In Group Policy Management, create or edit a GPO linked to the OU with the PCs.
3. Go to **Computer Configuration > Policies > Software Settings > Software installation**, then **New > Package**, and pick the MSI by its UNC path (not a mapped drive).
4. Choose **Assigned**. The default Advanced options are fine.
5. PCs install it at the next restart (the install runs as SYSTEM before logon). Users get registered at their next logon, then restart Word.

To move to a newer release by hand: add the new MSI as a package, and on its **Upgrades** tab add the old package (*Package can upgrade over the existing package*). If you leave auto-update on (the default), PCs already update themselves from GitHub and you do not need to redeploy the MSI for each release; an older MSI is never installed over a newer self-updated release.

To remove it: right-click the package > **All Tasks > Remove > Immediately uninstall**.

## Deploy with Intune

**As a Windows MSI line-of-business app** (simplest): add the machine MSI as *Line-of-business app*, assign it to devices.

**As a Win32 app** (more control): wrap the MSI with the Win32 Content Prep Tool, then:

| Setting | Value |
|---|---|
| Install command | `msiexec /i "dhivehi-speller-office-0.1.1-machine.msi" /qn /l*v "%windir%\Temp\dvspell-install.log"` |
| Uninstall command | `msiexec /x "dhivehi-speller-office-0.1.1-machine.msi" /qn` |
| Install behaviour | System |
| Detection rule | Registry: key `HKEY_LOCAL_MACHINE\SOFTWARE\Dhivehi Speller`, value `Release`, *Version comparison*, *Greater than or equal to* `0.1.1` |

Use the `Release` value for detection, not the MSI product code. The product code changes with every release, and `Release` follows self-updates, so Intune does not try to reinstall an older MSI on a PC that already updated itself. Leave "associated with a 32-bit app" off.

For a per-user rollout use the `-user.msi` with *Install behaviour: User* and a detection rule on `HKEY_CURRENT_USER\SOFTWARE\Dhivehi Speller`, value `Release`.

To set the [policy values](#organisation-word-list) with Intune, use a PowerShell script or a remediation script that writes the registry values below (there is no ADMX template).

## Organisation word list

An optional list of words that are never flagged for everyone in your organisation (names, places, terms). Words need no new release: change the central file and PCs pick it up.

**Policy** (registry, all values optional). The updater reads the machine key; a per-user install also reads the same key under `HKCU` if the machine key has no value:

| Key | Value | Type | Meaning |
|---|---|---|---|
| `HKLM\SOFTWARE\Policies\Dhivehi Speller` | `OrgWordList` | `REG_SZ` | Where the list is: a file path (`\\fileserver\share\dhivehi-words.txt` or a local path) or an `https://` URL. |
| `HKLM\SOFTWARE\Policies\Dhivehi Speller` | `AutoUpdate` | `REG_DWORD` | `0` turns updates off. Any other value or no value: on. |
| `HKLM\SOFTWARE\Policies\Dhivehi Speller` | `UpdateSource` | `REG_SZ` | Another place for releases (see [Auto-update](#auto-update)). |

Example (as administrator):

```bat
reg add "HKLM\SOFTWARE\Policies\Dhivehi Speller" /v OrgWordList /t REG_SZ /d "\\fileserver\share\dhivehi-words.txt" /f
```

Deploy the value with a Group Policy Preferences registry item, a startup script or Intune.

How it works:

- The list file: one word per line, UTF-8 (or UTF-16 with a BOM), lines starting with `#` are comments, up to 8 MB.
- The update task copies it to `<install folder>\org-words.txt` each time it runs (daily). It also runs when `AutoUpdate` is `0`. Word reads the copy when it starts. To apply it at once, run the updater by hand (below) and restart Word.
- The machine task runs as SYSTEM, so for a UNC path the **computer account** needs read access to the file.
- If the file or URL cannot be reached, the last copy is kept. If the policy value is removed, the local copy is deleted at the next run.
- Only `https://` URLs and file paths are accepted.

Two other word lists, not set by policy:

| Where | Who | Notes |
|---|---|---|
| `<install folder>\dv-MV.lex` | everyone on this PC | Edited on the PC, kept across updates. One word per line. |
| `%APPDATA%\DhivehiSpeller\user.txt` | one user | Same format. Word's own *Add to Dictionary* also works and needs no file. |

## Auto-update

**What it does.** The install adds a scheduled task: *Dhivehi Speller Update* (machine install, runs as SYSTEM) or *Dhivehi Speller Update (<user name>)* (per-user install, runs as that user).

- **Schedule:** daily, starting at 10:00 with a random delay of up to 4 hours so that PCs do not all call at once. If the PC was off, it runs when the PC is next on (and a network is available). It runs on battery. The task is stopped after 30 minutes.
- It downloads `manifest.json` and `manifest.json.minisig` from the latest GitHub release, checks the signature with the public key built into the updater, and ignores a release that is not newer than the installed one.
- If newer, it downloads the zip for that exact release, checks its size and SHA-256 and the SHA-256 of every file against the signed manifest, unpacks it into a new version folder, and points the registrations at it.
- **Anything that fails the signature or checksum is rejected and nothing changes** (exit code 3, logged).
- Word is not closed. Word uses the new version at its next start. The previous version is kept for [rollback](#rollback); older ones are deleted once nothing has them open.
- A release that only changes word data (`data/`) replaces no program file at all.

**Run it by hand:**

```powershell
& "$env:ProgramFiles\Dhivehi Speller\<version>\dvspell-update.exe" update   | Out-Host
& "$env:ProgramFiles\Dhivehi Speller\<version>\dvspell-update.exe" status   | Out-Host
```

(For a per-user install use `%LOCALAPPDATA%\Programs\Dhivehi Speller\<version>\`.) `| Out-Host` makes PowerShell wait for the output; the updater is a Windows program that attaches to your console. The scope is chosen from where the exe is (under Program Files = machine, otherwise per-user); you can force it with `--machine` or `--user`.

**Turn updates off for all PCs:** set the policy

```bat
reg add "HKLM\SOFTWARE\Policies\Dhivehi Speller" /v AutoUpdate /t REG_DWORD /d 0 /f
```

The task still runs but only syncs the [word list](#organisation-word-list). You can also disable the scheduled task itself, but a reinstall creates it again, so the policy is the dependable way.

**Pin a version.** There is no "stay on version X" switch. Two ways:

1. Install the MSI of the version you want and set `AutoUpdate` to `0` (above). The PC stays there until you change it.
2. Point the updater at your own mirror, which holds only the release you approved:

   ```bat
   reg add "HKLM\SOFTWARE\Policies\Dhivehi Speller" /v UpdateSource /t REG_SZ /d "\\fileserver\share\dhivehi-releases" /f
   ```

   The folder (or an `https://` base URL) must hold the files of one release, unchanged: `manifest.json`, `manifest.json.minisig`, `dhivehi-speller-office-<version>.zip` and, for ARM64 PCs, `dhivehi-speller-office-<version>-arm64.zip`. The signature check is the same as for GitHub, so a mirror cannot serve anything that was not signed by the release key. To roll the organisation forward, replace the three files with those of the next release.

**No internet, or a proxy.**

- The speller itself needs no internet. Everything keeps working.
- If the update check cannot connect, it logs an error in `update.log`, changes nothing and tries again the next day. A PC with no network does not start the task at all (it runs once the network is back).
- The updater uses the Windows (WinHTTP) proxy settings and automatic proxy detection, and TLS 1.2 or 1.3. Allow `github.com` and the GitHub download host it redirects to (`*.githubusercontent.com`), or use an `UpdateSource` mirror.
- The updater sends a user agent of `dvspell-update/<version>` and no other data about the PC or its documents.

**Where to look:** `update.log` in the install folder (rotated at 512 KB); the registry key `HKLM\SOFTWARE\Dhivehi Speller` (per-user: `HKCU`) with `Release`, `AppVersion`, `PreviousAppVersion`, `DataVersion`, `PreviousDataVersion` and `Root`.

## Verify a release signature

Each release has `manifest.json` (version, and the SHA-256 of the zip and of every file in it) and `manifest.json.minisig` (its [minisign](https://jedisct1.github.io/minisign/) signature). The public key is also in the repository as [`packaging/minisign.pub`](../packaging/minisign.pub) and is built into the updater.

```
Key ID:      E4D04BE076E5121A
Public key:  RWQaEuV24EvQ5NW1EcNIvXRG2xZmpMMiVY9OAjFYV+j3IVxzgAbNUpC7
```

From a folder holding `manifest.json`, `manifest.json.minisig` and the zip of the release:

```powershell
# 1. the signature on the manifest (reads manifest.json.minisig)
minisign -Vm manifest.json -P RWQaEuV24EvQ5NW1EcNIvXRG2xZmpMMiVY9OAjFYV+j3IVxzgAbNUpC7
# 2. the zip matches the signed manifest
(Get-FileHash .\dhivehi-speller-office-0.1.1.zip -Algorithm SHA256).Hash.ToLower()
(Get-Content manifest.json -Raw | ConvertFrom-Json).zip.sha256
```

Step 1 must print `Signature and comment signature verified`, and the two hashes in step 2 must be equal. Or let the updater do all of it (it also checks every file inside the zip):

```powershell
& "$env:ProgramFiles\Dhivehi Speller\<version>\dvspell-update.exe" verify "C:\path\to\that\folder" | Out-Host
```

It prints `OK: <version> is signed by the release key and complete`, or `REJECTED: ...` and exit code 3.

The MSI files carry the same signed manifest and zip, and the installer checks the signature during install (`update.log` shows `manifest signature OK`). The MSI file itself has no separate signature, so download it from the GitHub release page.

## Uninstall and rollback

### Uninstall

- **By hand:** Settings > Apps > Installed apps > *Dhivehi Speller* > Uninstall.
- **Silent, with the MSI:** `msiexec /x "dhivehi-speller-office-0.1.1-machine.msi" /qn` (use the same MSI that is installed, machine or user).
- **Silent, by product code** (the code changes with each release, so look it up):

  ```powershell
  Get-ChildItem HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall |
    Get-ItemProperty | Where-Object DisplayName -eq 'Dhivehi Speller' |
    Select-Object PSChildName, DisplayVersion
  # then: msiexec /x "{the PSChildName value}" /qn
  ```

  For a per-user install look under `HKCU:` instead.
- **GPO:** remove the package from Software installation (*Immediately uninstall*). **Intune:** use the uninstall command above or remove the assignment with *Uninstall* intent.

The uninstall removes the speller and add-in registrations (for a machine install: for every user profile on the PC, also those not logged on), Active Setup, the update task, the registry state under `Dhivehi Speller` and every version folder. Files that Word still has open are deleted at the next restart (machine) or the next logon (per-user).

It leaves behind: the policy values (`HKLM\SOFTWARE\Policies\Dhivehi Speller` belongs to the administrator) and each user's own word list `%APPDATA%\DhivehiSpeller\user.txt`.

Flat installs made by the old scripts: close Word, then run `uninstall-user.ps1` (or `uninstall.ps1` as administrator) from the install folder.

### Rollback

The updater keeps the previous version side by side. To go back (administrator for a machine install):

```powershell
& "$env:ProgramFiles\Dhivehi Speller\<version>\dvspell-update.exe" rollback | Out-Host
```

It points Word back to the previous program and word data. Restart Word. Rollback does not install the same release again: the next **newer** release is installed on a later update run. To stay on the old version, also set `AutoUpdate` to `0`.

If a version has been removed already ("no previous version to go back to"), uninstall and install the older MSI.

## Troubleshooting for IT

Run `dvspell-update.exe status` (path above). It shows the scope, install folder, installed release, update source, whether auto-update is on, the word list policy and the task name.

| Check | Where |
|---|---|
| Update and install log | `update.log` in the install folder |
| Scheduled task and its last result | Task Scheduler > *Dhivehi Speller Update* |
| Speller registered for a user | `HKCU\Software\Microsoft\Shared Tools\Proofing Tools\1.0\Override\dv-MV`: `DLL64` points to `...\<version>\dvspell64.dll`, `LEX64` to `dv-MV.lex` |
| Add-in registered | `HKCU\Software\Microsoft\Office\Word\Addins\DhivehiSpeller.Connect`, `LoadBehavior` = 3 |
| Per-user registration for new users (machine install) | `HKLM\SOFTWARE\Microsoft\Active Setup\Installed Components\{64E3FEC7-9E73-412D-B3DA-C3746946D7FD}` |
| Registration of one user, by hand | run `dvspell-register.exe --status` (or with no argument to register) from `<install folder>\<version>\` as that user |

- Click-to-Run Word ignores the machine copy of the speller key, so the registration is per user (that is what Active Setup does). A user who has never logged on since the install is not registered yet.
- If Word disabled the add-in, it appears under **File > Options > Add-ins > Manage: Disabled Items**; select it and click **Enable**. The speller itself is not an add-in and is not affected.
- Exit codes of `dvspell-update.exe`: `0` done or nothing to do, `1` error, `3` release rejected (bad signature or checksum), `2` bad command line.
- Technical background: [ADVANCED.md](ADVANCED.md).
