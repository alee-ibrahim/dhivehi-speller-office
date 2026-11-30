<#
.SYNOPSIS
 Turns on Divehi spell checking in the new Outlook for Windows (olk.exe) for the
 current user. Runs at every logon (install.ps1 / install-user.ps1 register it),
 because Outlook can put its spelling languages back.

 The new Outlook shows mail in WebView2, which checks a language with the Windows
 spell checker (dvspell_winspell.dll) once it is one of its spellcheck languages.
 There is no policy for that, so this script edits the WebView2 profile's
 preferences file:

   %LOCALAPPDATA%\Microsoft\Olk\EBWebView\Default\Preferences
     spellcheck.dictionaries   "dv" added (first)
     intl.selected_languages   ",dv" appended
     intl.accept_languages     ",dv" appended (created from selected_languages if missing)
     spellcheck.use_spelling_service = false, only when not set

 - Nothing happens while Outlook (olk.exe, its background sync helper olkBg.exe,
   or a WebView2 process of its profile) is running: it keeps the preferences in
   memory and writes them back. The next logon tries again. With
   -StopBackgroundSync (used by the logon Run value), when only the background
   sync helper holds the profile, it is stopped first; Outlook starts it again.
 - Nothing happens when the file does not exist (Outlook never started).
 - The first run keeps a copy of the file as Preferences.dvspell-backup.
 - What was added is recorded in Preferences.dvspell.json, so -Remove takes away
   only that. A result line is written to %TEMP%\dhivehi-speller-outlook.log.
.PARAMETER Path
 Preferences file(s) to edit. Default: the current user's.
.PARAMETER AllProfiles
 Every profile on the PC (C:\Users\*), for the machine uninstaller. Run as administrator.
.PARAMETER Remove
 Undo what earlier runs added.
.PARAMETER StopBackgroundSync
 Stop Outlook's background sync helper when it is the only process using the profile.
#>
param([string[]]$Path, [switch]$AllProfiles, [switch]$Remove, [switch]$StopBackgroundSync)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Web.Extensions

$rel = 'AppData\Local\Microsoft\Olk\EBWebView\Default\Preferences'
if (-not $Path) {
  if ($AllProfiles) {
    $Path = @(Get-CimInstance Win32_UserProfile | Where-Object { -not $_.Special } | ForEach-Object { Join-Path $_.LocalPath $rel })
  } else {
    $Path = @(Join-Path $env:LOCALAPPDATA 'Microsoft\Olk\EBWebView\Default\Preferences')
  }
}

function Get-ProfileProcesses([string]$ProfileDir) {
  # Processes that use this Outlook profile: olk.exe / olkBg.exe of its user (owner
  # compared with the profile folder, user or user.DOMAIN; an owner that cannot be
  # read counts as this user) and WebView2 processes with this user data folder.
  $udd = (Split-Path $ProfileDir -Parent).ToLower()
  $leaf = Split-Path ($udd -replace '\\appdata\\local\\microsoft\\olk\\ebwebview$', '') -Leaf
  $r = @{ Outlook = @(); Background = @(); WebView = @() }
  foreach ($p in @(Get-CimInstance Win32_Process -Filter "Name='olk.exe' OR Name='olkBg.exe' OR Name='msedgewebview2.exe'" -ErrorAction SilentlyContinue)) {
    if ($p.Name -eq 'msedgewebview2.exe') {
      if ("$($p.CommandLine)".ToLower().Contains($udd)) { $r.WebView += $p }
      continue
    }
    $o = Invoke-CimMethod -InputObject $p -MethodName GetOwner -ErrorAction SilentlyContinue
    $u = if ($o -and $o.User) { $o.User.ToLower() } else { $null }
    if (-not $u -or $leaf -eq $u -or $leaf.StartsWith("$u.")) {
      if ($p.Name -eq 'olk.exe') { $r.Outlook += $p } else { $r.Background += $p }
    }
  }
  return $r
}

# $null when the profile is free (after stopping background sync if allowed), else why not.
function Test-ProfileBusy([string]$ProfileDir) {
  $r = Get-ProfileProcesses $ProfileDir
  if ($r.Outlook) { return 'Outlook is running' }
  if (-not $r.Background -and -not $r.WebView) { return $null }
  if (-not $StopBackgroundSync -or -not $r.Background) { return 'Outlook (background sync) is running' }
  # Only Outlook's background sync helper holds the profile: stop it and its WebView2
  # processes (killed, so they write nothing); Outlook starts it again when needed.
  foreach ($p in @($r.Background) + @($r.WebView)) { Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue }
  foreach ($i in 1..20) {
    $r = Get-ProfileProcesses $ProfileDir
    if (-not ($r.Outlook -or $r.Background -or $r.WebView)) { return $null }
    Start-Sleep -Milliseconds 250
  }
  return 'Outlook background sync did not stop'
}

function Add-Lang([string]$List, [string]$Lang) {
  $items = @("$List".Split(',') | ForEach-Object { $_.Trim() } | Where-Object { $_ })
  if ($items -contains $Lang) { return $null }
  return (@($items) + $Lang) -join ','
}
function Remove-Lang([string]$List, [string]$Lang) {
  return (@("$List".Split(',') | ForEach-Object { $_.Trim() } | Where-Object { $_ -and $_ -ne $Lang })) -join ','
}

function Update-Prefs([string]$File) {
  if (-not (Test-Path -LiteralPath $File)) { return 'no Outlook profile (file absent); nothing to do' }
  $busy = Test-ProfileBusy (Split-Path $File -Parent)
  if ($busy) { return "$busy; skipped (next logon tries again)" }
  $ser = New-Object System.Web.Script.Serialization.JavaScriptSerializer
  $ser.MaxJsonLength = [int]::MaxValue
  $ser.RecursionLimit = 1000
  $text = [IO.File]::ReadAllText($File)
  $prefs = $ser.DeserializeObject($text)
  if ($prefs -isnot [System.Collections.Generic.Dictionary[string, object]]) { throw "$File is not a JSON object" }
  $markFile = "$File.dvspell.json"
  $mark = @{}
  if (Test-Path -LiteralPath $markFile) {
    $m = $ser.DeserializeObject([IO.File]::ReadAllText($markFile))
    foreach ($k in $m.Keys) { $mark[$k] = $m[$k] }
  }
  $changes = @()
  foreach ($k in 'spellcheck', 'intl') {
    if (-not $prefs.ContainsKey($k) -or $prefs[$k] -isnot [System.Collections.Generic.Dictionary[string, object]]) {
      if ($Remove) { continue }
      $prefs[$k] = New-Object 'System.Collections.Generic.Dictionary[string,object]'
    }
  }
  $sc = $prefs['spellcheck']; $intl = $prefs['intl']
  if (-not $Remove) {
    $d = @(); if ($sc.ContainsKey('dictionaries') -and $sc['dictionaries']) { $d = @($sc['dictionaries']) }
    if ($d -notcontains 'dv') { $sc['dictionaries'] = [object[]](@('dv') + $d); $mark['dictionaries'] = $true; $changes += 'spellcheck.dictionaries +dv' }
    if ($sc.ContainsKey('use_spelling_service') -eq $false) { $sc['use_spelling_service'] = $false; $mark['use_spelling_service'] = 'created'; $changes += 'spellcheck.use_spelling_service = false' }
    $sel = if ($intl.ContainsKey('selected_languages')) { "$($intl['selected_languages'])" } else { '' }
    $n = Add-Lang $sel 'dv'
    if ($null -ne $n) { $intl['selected_languages'] = $n; $mark['selected_languages'] = $true; $changes += 'intl.selected_languages +dv' }
    if ($intl.ContainsKey('accept_languages')) {
      $n = Add-Lang "$($intl['accept_languages'])" 'dv'
      if ($null -ne $n) { $intl['accept_languages'] = $n; if (-not $mark['accept_languages']) { $mark['accept_languages'] = 'appended' }; $changes += 'intl.accept_languages +dv' }
    } else {
      $intl['accept_languages'] = "$($intl['selected_languages'])"; $mark['accept_languages'] = 'created'; $changes += 'intl.accept_languages created'
    }
  } else {
    if (-not $mark.Count) { return 'nothing recorded; nothing to remove' }
    if ($mark['dictionaries'] -and $sc -and $sc.ContainsKey('dictionaries')) {
      # Plain strings only: pipeline output is wrapped in PSObjects, which the serializer rejects.
      $keep = New-Object System.Collections.Generic.List[object]
      foreach ($x in @($sc['dictionaries'])) { if ("$x" -ne 'dv') { $keep.Add([string]$x) } }
      $sc['dictionaries'] = $keep.ToArray(); $changes += 'spellcheck.dictionaries -dv'
    }
    if ($mark['use_spelling_service'] -eq 'created' -and $sc -and $sc.ContainsKey('use_spelling_service')) { [void]$sc.Remove('use_spelling_service'); $changes += 'spellcheck.use_spelling_service removed' }
    if ($intl) {
      if ($mark['selected_languages'] -and $intl.ContainsKey('selected_languages')) { $intl['selected_languages'] = Remove-Lang "$($intl['selected_languages'])" 'dv'; $changes += 'intl.selected_languages -dv' }
      if ($mark['accept_languages'] -eq 'created') { [void]$intl.Remove('accept_languages'); $changes += 'intl.accept_languages removed' }
      elseif ($mark['accept_languages'] -and $intl.ContainsKey('accept_languages')) { $intl['accept_languages'] = Remove-Lang "$($intl['accept_languages'])" 'dv'; $changes += 'intl.accept_languages -dv' }
    }
  }
  if ($changes) {
    $bak = "$File.dvspell-backup"
    if (-not $Remove -and -not (Test-Path -LiteralPath $bak)) { Copy-Item -LiteralPath $File -Destination $bak }
    $tmp = "$File.dvspell-tmp"
    try {
      [IO.File]::WriteAllText($tmp, $ser.Serialize($prefs), (New-Object System.Text.UTF8Encoding($false)))
      [void]$ser.DeserializeObject([IO.File]::ReadAllText($tmp))   # written file must parse
      [IO.File]::Replace($tmp, $File, [NullString]::Value)
    } finally { Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue }
  }
  if ($Remove) {
    Remove-Item -LiteralPath $markFile, "$File.dvspell-backup" -Force -ErrorAction SilentlyContinue
  } elseif ($changes) {
    [IO.File]::WriteAllText($markFile, $ser.Serialize($mark))
  }
  if ($changes) { return ($changes -join '; ') } else { return 'already set' }
}

$log = @()
foreach ($f in $Path) {
  try { $r = Update-Prefs $f } catch { $r = "ERROR: $($_.Exception.Message)" }
  $line = '{0:yyyy-MM-dd HH:mm:ss} {1}{2}: {3}' -f (Get-Date), $(if ($Remove) { '[remove] ' } else { '' }), $f, $r
  $log += $line
  $line
}
if (-not $AllProfiles -and $env:TEMP) { Set-Content -Path (Join-Path $env:TEMP 'dhivehi-speller-outlook.log') -Value $log -Encoding UTF8 -ErrorAction SilentlyContinue }
