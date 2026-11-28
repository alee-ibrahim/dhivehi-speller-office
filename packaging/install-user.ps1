<#
.SYNOPSIS
 Per-user install, no administrator rights needed: copies the speller to
 "%LOCALAPPDATA%\Programs\DhivehiSpeller" and registers it for the current
 user only (HKCU). Restart Word afterwards. Undo: uninstall-user.ps1.
#>
param([string]$Target = (Join-Path $env:LOCALAPPDATA 'Programs\DhivehiSpeller'))
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force -Path $Target | Out-Null
Copy-Item -Force -Path (Join-Path $PSScriptRoot '*') -Destination $Target -Exclude 'install.ps1', 'uninstall.ps1'
& (Join-Path $Target 'dvspell-register.exe')
Write-Host "Installed to $Target for $env:USERNAME. Restart Word, then set the text language to Divehi."
