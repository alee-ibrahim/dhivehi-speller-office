<#
.SYNOPSIS
 Undoes install-user.ps1: removes the current user's registration (and Word's
 disabled-add-in entries for the speller), then the files. Close Word first,
 or the DLL stays in use and the folder cannot be deleted.
#>
param([string]$Target = (Join-Path $env:LOCALAPPDATA 'Programs\DhivehiSpeller'))
$reg = Join-Path $Target 'dvspell-register.exe'
if (Test-Path $reg) { & $reg --remove }
# Windows spell checker provider: only when it points into the install folder.
function Unregister-DvWinSpell([string]$Hive, [string]$Folder) {
  $c = "$($Hive):\SOFTWARE\Classes\CLSID\{1293F93D-24AA-416C-AA0F-061234751878}"
  $p = (Get-ItemProperty "$c\InprocServer32" -ErrorAction SilentlyContinue).'(default)'
  if ($p -and $p.ToLower().Contains($Folder.ToLower())) {
    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $c, "$($Hive):\SOFTWARE\Microsoft\Spelling\Spellers\DhivehiSpeller"
    "removed the Windows spell checker registration ($Hive)"
  }
}
Unregister-DvWinSpell 'HKCU' $Target
# New Outlook: the logon Run value, then what outlook-spell.ps1 added (skipped while
# Outlook runs: close it and run outlook-spell.ps1 -Remove).
Remove-ItemProperty -Path 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Run' -Name 'DhivehiSpellerOutlook' -ErrorAction SilentlyContinue
$os = Join-Path $Target 'outlook-spell.ps1'
if (Test-Path $os) { & $os -Remove -StopBackgroundSync }
Set-Location $env:TEMP
Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $Target
if (Test-Path $Target) { Write-Warning "$Target is in use: close Word and run this again." } else { "removed $Target" }
