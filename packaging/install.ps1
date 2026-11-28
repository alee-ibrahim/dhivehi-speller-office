<#
.SYNOPSIS
 Installs the Dhivehi speller for Word. Run as administrator from the build folder.

 - copies this folder to "%ProgramFiles%\Dhivehi Speller";
 - adds an Active Setup component, so every user gets the per-user Office
   registration (HKCU ...\Proofing Tools\1.0\Override\dv-MV) at their next logon;
 - registers the current user straight away.
 Undo: uninstall.ps1.
#>
param([string]$Target = (Join-Path $env:ProgramFiles 'Dhivehi Speller'))
$ErrorActionPreference = 'Stop'
$Guid = '{64E3FEC7-9E73-412D-B3DA-C3746946D7FD}'
$Version = '0,1,0,0'
New-Item -ItemType Directory -Force -Path $Target | Out-Null
Copy-Item -Recurse -Force -Path (Join-Path $PSScriptRoot '*') -Destination $Target
$as = "HKLM:\SOFTWARE\Microsoft\Active Setup\Installed Components\$Guid"
New-Item -Force -Path $as | Out-Null
Set-ItemProperty $as -Name '(default)' -Value 'Dhivehi Speller'
Set-ItemProperty $as -Name 'ComponentID' -Value 'DhivehiSpeller'
Set-ItemProperty $as -Name 'Version' -Value $Version
Set-ItemProperty $as -Name 'StubPath' -Value ('"{0}"' -f (Join-Path $Target 'dvspell-register.exe'))
New-ItemProperty $as -Name 'IsInstalled' -Value 1 -PropertyType DWord -Force | Out-Null
& (Join-Path $Target 'dvspell-register.exe')
Write-Host "Installed to $Target; Active Setup $Guid v$Version"
