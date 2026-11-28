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
# Companion Word add-in: COM class machine-wide (per-user classes are ignored in elevated processes).
$addin = Join-Path $Target 'DhivehiSpellerAddin.dll'
if (Test-Path $addin) {
  $clsid = 'HKLM:\SOFTWARE\Classes\CLSID\{5870369D-956F-4F74-AE69-41A1EA61F28A}'
  foreach ($sub in 'InprocServer32', 'InprocServer32\1.0.0.0') {
    $k = "$clsid\$sub"
    New-Item -Force -Path $k | Out-Null
    if ($sub -eq 'InprocServer32') { Set-ItemProperty $k '(default)' 'mscoree.dll'; Set-ItemProperty $k 'ThreadingModel' 'Both' }
    Set-ItemProperty $k 'Class' 'DhivehiSpeller.Connect'
    Set-ItemProperty $k 'Assembly' 'DhivehiSpellerAddin, Version=1.0.0.0, Culture=neutral, PublicKeyToken=null'
    Set-ItemProperty $k 'RuntimeVersion' 'v4.0.30319'
    Set-ItemProperty $k 'CodeBase' ('file:///' + $addin.Replace('\', '/'))
  }
  New-Item -Force -Path "$clsid\ProgId" -Value 'DhivehiSpeller.Connect' | Out-Null
  New-Item -Force -Path 'HKLM:\SOFTWARE\Classes\DhivehiSpeller.Connect' -Value 'DhivehiSpeller.Connect' | Out-Null
  New-Item -Force -Path 'HKLM:\SOFTWARE\Classes\DhivehiSpeller.Connect\CLSID' -Value '{5870369D-956F-4F74-AE69-41A1EA61F28A}' | Out-Null
}
$as = "HKLM:\SOFTWARE\Microsoft\Active Setup\Installed Components\$Guid"
New-Item -Force -Path $as | Out-Null
Set-ItemProperty $as -Name '(default)' -Value 'Dhivehi Speller'
Set-ItemProperty $as -Name 'ComponentID' -Value 'DhivehiSpeller'
Set-ItemProperty $as -Name 'Version' -Value $Version
Set-ItemProperty $as -Name 'StubPath' -Value ('"{0}"' -f (Join-Path $Target 'dvspell-register.exe'))
New-ItemProperty $as -Name 'IsInstalled' -Value 1 -PropertyType DWord -Force | Out-Null
& (Join-Path $Target 'dvspell-register.exe')
Write-Host "Installed to $Target; Active Setup $Guid v$Version"
