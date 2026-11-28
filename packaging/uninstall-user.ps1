<#
.SYNOPSIS
 Undoes install-user.ps1: removes the current user's registration (and Word's
 disabled-add-in entries for the speller), then the files. Close Word first,
 or the DLL stays in use and the folder cannot be deleted.
#>
param([string]$Target = (Join-Path $env:LOCALAPPDATA 'Programs\DhivehiSpeller'))
$reg = Join-Path $Target 'dvspell-register.exe'
if (Test-Path $reg) { & $reg --remove }
Set-Location $env:TEMP
Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $Target
if (Test-Path $Target) { Write-Warning "$Target is in use: close Word and run this again." } else { "removed $Target" }
