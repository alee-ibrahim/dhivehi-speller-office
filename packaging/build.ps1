<#
.SYNOPSIS
 Builds the speller and lays out the install folders under dist\.

   dist\DhivehiSpeller\        our own in-process speller (default)
     dvspell64.dll             Office speller DLL (CSAPI); engine + data built in
     dvspell_addin.dll         Word COM add-in (native): re-enables checking on Thaana marked Do not check spelling
     dv-MV.lex                 organisation word list (LEX64)
     dvspell-register.exe      per-user registration (Active Setup stub)
     install.ps1, uninstall.ps1, licences
   -WithWinSpell (opt-in, experimental; causes Defender ASR popups where Office child-process
   blocking is on) also adds dvspell_winspell.dll and browser-policy.ps1.

   dist\DhivehiSpeller-bridge\ fallback: Tino Didriksen's bridge + our helper exe
     office32.dll, office64.dll   NOT built here and never committed: downloaded by
                                  fetch-tino-bridge.ps1 only with -WithBridge (licence pending)
     speller.ini, backend\dv-speller.exe, dvspell-register.exe, install/uninstall
#>
param([switch]$WithBridge, [switch]$WithWinSpell)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Push-Location $root
try {
  mise exec -- cargo build --release
  if ($LASTEXITCODE) { throw 'cargo build failed' }
  $rel = Join-Path $root 'target\release'
  $dist = Join-Path $root 'dist'
  Remove-Item -Recurse -Force $dist -ErrorAction SilentlyContinue
  $licences = "$root\LICENSE", "$root\data\NOTICE.md"
  $scripts = "$PSScriptRoot\install.ps1", "$PSScriptRoot\uninstall.ps1", "$PSScriptRoot\install-user.ps1", "$PSScriptRoot\uninstall-user.ps1"

  $a = (New-Item -ItemType Directory -Force (Join-Path $dist 'DhivehiSpeller')).FullName
  Copy-Item "$rel\dvspell64.dll", "$rel\dvspell_addin.dll", "$rel\dvspell-register.exe", "$PSScriptRoot\dv-MV.lex" $a
  Copy-Item ($scripts + $licences) $a
  if ($WithWinSpell) { Copy-Item "$rel\dvspell_winspell.dll", "$PSScriptRoot\browser-policy.ps1" $a }

  $b = (New-Item -ItemType Directory -Force (Join-Path $dist 'DhivehiSpeller-bridge')).FullName
  New-Item -ItemType Directory -Force (Join-Path $b 'backend') | Out-Null
  Copy-Item "$rel\dv-speller.exe" (Join-Path $b 'backend')
  Copy-Item "$rel\dvspell-register.exe", "$PSScriptRoot\speller.ini" $b
  Copy-Item ($scripts + $licences) $b
  if ($WithBridge) { & "$PSScriptRoot\fetch-tino-bridge.ps1" -OutDir $b }

  Get-ChildItem -Recurse -File $dist | ForEach-Object { '{0,10:N0}  {1}' -f $_.Length, $_.FullName.Substring($dist.Length + 1) }
} finally { Pop-Location }
