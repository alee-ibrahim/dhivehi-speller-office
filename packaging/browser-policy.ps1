<#
.SYNOPSIS
 Turns on Dhivehi spell checking in Microsoft Edge and Google Chrome for every
 user on the PC, through the browsers' machine policies. Run as administrator.

 Edge and Chrome on Windows check a language with the Windows spellchecker when
 they have no dictionary of their own for it, so with dvspell_winspell.dll
 registered they check Divehi once "dv" is one of their spellcheck languages.
 The policies make that automatic:

   HKLM\SOFTWARE\Policies\Microsoft\Edge   SpellcheckEnabled = 1, SpellcheckLanguage\<n> = dv
   HKLM\SOFTWARE\Policies\Google\Chrome    SpellcheckEnabled = 1, SpellcheckLanguage\<n> = dv

 SpellcheckLanguage adds Divehi to the languages the user has turned on; it does
 not replace them. Existing policies are merged, never overwritten:
 - SpellcheckEnabled is set only when it is not set already (a value of 0, set by
   an administrator to turn spell checking off, is left alone, and then the
   language policy has no effect);
 - "dv" is added as the next entry of an existing SpellcheckLanguage list, unless
   it is there already.
 What this script added is recorded under HKLM\SOFTWARE\Dhivehi Speller\BrowserPolicy,
 so -Remove takes away only that.

 Policies managed by Group Policy are rewritten at each refresh: where a GPO sets
 SpellcheckLanguage, add "dv" in the GPO instead.
.PARAMETER Remove
 Undo what an earlier run added.
#>
param([switch]$Remove)
$ErrorActionPreference = 'Stop'
$marker = 'HKLM:\SOFTWARE\Dhivehi Speller\BrowserPolicy'
$browsers = [ordered]@{ Edge = 'HKLM:\SOFTWARE\Policies\Microsoft\Edge'; Chrome = 'HKLM:\SOFTWARE\Policies\Google\Chrome' }

function Remove-IfEmpty([string]$Key) {
  if ((Test-Path $Key) -and -not (Get-ChildItem $Key) -and -not (Get-Item $Key).Property) { Remove-Item $Key }
}

if (-not $Remove) {
  # New-Item -Force would empty an existing key, so only create missing ones.
  if (-not (Test-Path $marker)) { New-Item -Force -Path $marker | Out-Null }
  foreach ($b in $browsers.Keys) {
    $k = $browsers[$b]
    if (-not (Test-Path "$k\SpellcheckLanguage")) { New-Item -Force -Path "$k\SpellcheckLanguage" | Out-Null }
    $enabled = (Get-ItemProperty $k -ErrorAction SilentlyContinue).SpellcheckEnabled
    if ($null -eq $enabled) {
      New-ItemProperty -Force -Path $k -Name SpellcheckEnabled -PropertyType DWord -Value 1 | Out-Null
      New-ItemProperty -Force -Path $marker -Name "$($b)SpellcheckEnabled" -PropertyType DWord -Value 1 | Out-Null
      "$($b): SpellcheckEnabled = 1"
    } elseif ($enabled -eq 0) {
      Write-Warning "$($b): SpellcheckEnabled is 0 (spell checking turned off by policy); left as it is, so Divehi stays off"
    } else { "$($b): SpellcheckEnabled already $enabled" }
    $list = Get-Item "$k\SpellcheckLanguage"
    $names = @($list.Property)
    if ($names | Where-Object { "$($list.GetValue($_))".Trim() -in 'dv', 'dv-MV' }) {
      "$($b): SpellcheckLanguage already has Divehi"
    } else {
      $n = 1 + (@($names | Where-Object { $_ -match '^\d+$' } | ForEach-Object { [int]$_ }) + 0 | Measure-Object -Maximum).Maximum
      New-ItemProperty -Force -Path "$k\SpellcheckLanguage" -Name "$n" -PropertyType String -Value 'dv' | Out-Null
      New-ItemProperty -Force -Path $marker -Name "$($b)SpellcheckLanguage" -PropertyType String -Value "$n" | Out-Null
      "$($b): SpellcheckLanguage\$n = dv"
    }
  }
} else {
  if (-not (Test-Path $marker)) { 'no browser policies recorded; nothing to remove'; return }
  $m = Get-ItemProperty $marker
  foreach ($b in $browsers.Keys) {
    $k = $browsers[$b]
    $n = $m."$($b)SpellcheckLanguage"
    if ($n -and "$((Get-ItemProperty "$k\SpellcheckLanguage" -ErrorAction SilentlyContinue).$n)" -eq 'dv') {
      Remove-ItemProperty -Path "$k\SpellcheckLanguage" -Name "$n"
      "$($b): removed SpellcheckLanguage\$n"
    }
    if ($m."$($b)SpellcheckEnabled" -and (Get-ItemProperty $k -ErrorAction SilentlyContinue).SpellcheckEnabled -eq 1) {
      Remove-ItemProperty -Path $k -Name SpellcheckEnabled
      "$($b): removed SpellcheckEnabled"
    }
    Remove-IfEmpty "$k\SpellcheckLanguage"
    Remove-IfEmpty $k
  }
  Remove-IfEmpty 'HKLM:\SOFTWARE\Policies\Google'
  Remove-Item -Force -Path $marker
  Remove-IfEmpty 'HKLM:\SOFTWARE\Dhivehi Speller'
}
