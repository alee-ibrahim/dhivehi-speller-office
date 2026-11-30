<#
.SYNOPSIS
 Per-user install, no administrator rights needed: copies the speller to
 "%LOCALAPPDATA%\Programs\DhivehiSpeller" and registers it for the current
 user only (HKCU). Restart Word afterwards. Also runs outlook-spell.ps1 now and
 at every logon (HKCU Run value) for the new Outlook. Undo: uninstall-user.ps1.
#>
param([string]$Target = (Join-Path $env:LOCALAPPDATA 'Programs\DhivehiSpeller'))
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force -Path $Target | Out-Null
Copy-Item -Force -Path (Join-Path $PSScriptRoot '*') -Destination $Target -Exclude 'install.ps1', 'uninstall.ps1'
# Windows spell checker provider (dvspell_winspell.dll): Divehi in apps that use the
# Windows spellchecker (Edge, WebView2 apps). Registered as the Spell Checking API
# documentation describes; HIVE is HKLM (all users) or HKCU (this user).
function Register-DvWinSpell([string]$Hive, [string]$Dll) {
  $clsid = '{1293F93D-24AA-416C-AA0F-061234751878}'
  $c = "$($Hive):\SOFTWARE\Classes\CLSID\$clsid"
  New-Item -Force -Path $c -Value 'Dhivehi Speller' | Out-Null
  Set-ItemProperty $c 'AppId' $clsid
  New-Item -Force -Path "$c\Version" -Value '1.0' | Out-Null
  New-Item -Force -Path "$c\InprocServer32" -Value $Dll | Out-Null
  Set-ItemProperty "$c\InprocServer32" 'ThreadingModel' 'Both'
  New-Item -Force -Path "$($Hive):\SOFTWARE\Microsoft\Spelling\Spellers\DhivehiSpeller" | Out-Null
  Set-ItemProperty "$($Hive):\SOFTWARE\Microsoft\Spelling\Spellers\DhivehiSpeller" 'CLSID' $clsid
}
& (Join-Path $Target 'dvspell-register.exe')
$ws = Join-Path $Target 'dvspell_winspell.dll'
if (Test-Path $ws) {
  # The spell checking host runs in an app container: ALL APPLICATION PACKAGES must be able to read the files.
  & icacls.exe $Target /grant '*S-1-15-2-1:(OI)(CI)RX' | Out-Null
  Register-DvWinSpell 'HKCU' $ws
}
# New Outlook (olk.exe): Divehi in its spelling languages, now and at every logon.
$olk = 'conhost.exe --headless powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -File "{0}" -StopBackgroundSync' -f (Join-Path $Target 'outlook-spell.ps1')
New-ItemProperty -Force -Path 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Run' -Name 'DhivehiSpellerOutlook' -PropertyType String -Value $olk | Out-Null
& (Join-Path $Target 'outlook-spell.ps1') -StopBackgroundSync
Write-Host "Installed to $Target for $env:USERNAME. Restart Word, then set the text language to Divehi."
