<#
.SYNOPSIS
 Installs the Dhivehi speller for Word. Run as administrator from the build folder.

 - copies this folder to "%ProgramFiles%\Dhivehi Speller";
 - adds an Active Setup component, so every user gets the per-user Office
   registration (HKCU ...\Proofing Tools\1.0\Override\dv-MV) at their next logon;
 - registers the current user straight away;
 - runs outlook-spell.ps1 now and at every user's logon (HKLM Run value), which
   adds Divehi to the new Outlook's spelling languages while Outlook is closed;
 - registers the Windows spell checker provider and, unless -NoBrowserPolicy,
   sets the Edge and Chrome policies that turn on Divehi spell checking for
   every user (browser-policy.ps1; merged into existing policies).
 Undo: uninstall.ps1.
#>
param([string]$Target = (Join-Path $env:ProgramFiles 'Dhivehi Speller'), [switch]$NoBrowserPolicy)
$ErrorActionPreference = 'Stop'
$Guid = '{64E3FEC7-9E73-412D-B3DA-C3746946D7FD}'
$Version = '0,1,0,0'
New-Item -ItemType Directory -Force -Path $Target | Out-Null
Copy-Item -Recurse -Force -Path (Join-Path $PSScriptRoot '*') -Destination $Target
# Companion Word add-in (native COM DLL): class registered machine-wide, since COM
# ignores per-user classes in elevated processes. The Word add-in key is per user
# (dvspell-register.exe, through Active Setup).
$addin = Join-Path $Target 'dvspell_addin.dll'
if (Test-Path $addin) {
  $clsid = 'HKLM:\SOFTWARE\Classes\CLSID\{5870369D-956F-4F74-AE69-41A1EA61F28A}'
  New-Item -Force -Path "$clsid\InprocServer32" -Value $addin | Out-Null
  Set-ItemProperty "$clsid\InprocServer32" 'ThreadingModel' 'Apartment'
  New-Item -Force -Path "$clsid\ProgId" -Value 'DhivehiSpeller.Connect' | Out-Null
  New-Item -Force -Path 'HKLM:\SOFTWARE\Classes\DhivehiSpeller.Connect' -Value 'DhivehiSpeller.Connect' | Out-Null
  New-Item -Force -Path 'HKLM:\SOFTWARE\Classes\DhivehiSpeller.Connect\CLSID' -Value '{5870369D-956F-4F74-AE69-41A1EA61F28A}' | Out-Null
}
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
$ws = Join-Path $Target 'dvspell_winspell.dll'
if (Test-Path $ws) {
  Register-DvWinSpell 'HKLM' $ws
  if (-not $NoBrowserPolicy) { & (Join-Path $Target 'browser-policy.ps1') }
}
$as = "HKLM:\SOFTWARE\Microsoft\Active Setup\Installed Components\$Guid"
New-Item -Force -Path $as | Out-Null
Set-ItemProperty $as -Name '(default)' -Value 'Dhivehi Speller'
Set-ItemProperty $as -Name 'ComponentID' -Value 'DhivehiSpeller'
Set-ItemProperty $as -Name 'Version' -Value $Version
Set-ItemProperty $as -Name 'StubPath' -Value ('"{0}"' -f (Join-Path $Target 'dvspell-register.exe'))
New-ItemProperty $as -Name 'IsInstalled' -Value 1 -PropertyType DWord -Force | Out-Null
& (Join-Path $Target 'dvspell-register.exe')
# New Outlook (olk.exe): outlook-spell.ps1 adds Divehi to its spelling languages at
# every user's logon (Outlook can put them back; Active Setup would run only once).
# conhost --headless keeps the console window from showing.
$olk = 'conhost.exe --headless powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -File "{0}" -StopBackgroundSync' -f (Join-Path $Target 'outlook-spell.ps1')
New-ItemProperty -Force -Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Run' -Name 'DhivehiSpellerOutlook' -PropertyType String -Value $olk | Out-Null
& (Join-Path $Target 'outlook-spell.ps1') -StopBackgroundSync
Write-Host "Installed to $Target; Active Setup $Guid v$Version"
