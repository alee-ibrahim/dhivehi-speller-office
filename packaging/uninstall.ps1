<#
.SYNOPSIS
 Removes the Dhivehi speller. Run as administrator.

 - removes the per-user registration for the current user, every loaded user
   hive and (best effort) every unloaded profile hive, only where it points
   into the install folder;
 - clears Word's DisabledItems entries that name the speller (current user);
 - removes the Edge/Chrome spellcheck policies that install.ps1 added (only those);
 - cleans up old installs: the new Outlook logon Run value and, in every profile
   where Outlook is closed, the Divehi entries an earlier version added;
 - removes the Active Setup component, its per-user markers and the install folder.
#>
param([string]$Target = (Join-Path $env:ProgramFiles 'Dhivehi Speller'))
$ErrorActionPreference = 'Continue'
$Guid = '{64E3FEC7-9E73-412D-B3DA-C3746946D7FD}'
$reg = Join-Path $Target 'dvspell-register.exe'
if (Test-Path $reg) { & $reg --remove }
$sub = 'Software\Microsoft\Shared Tools\Proofing Tools\1.0\Override'
$tgt = $Target.ToLower()
function Remove-ForHive([string]$hive) {
  $k = "Registry::$hive\$sub\dv-MV"
  if (Test-Path $k) {
    $v = Get-ItemProperty $k -ErrorAction SilentlyContinue
    if ("$($v.DLL64)|$($v.DLL)".ToLower().Contains($tgt)) { Remove-Item -Recurse -Force $k; "removed $hive\$sub\dv-MV" }
  }
  $ov = "Registry::$hive\$sub"
  if ((Test-Path $ov) -and -not (Get-ChildItem $ov)) {
    $props = (Get-ItemProperty $ov).PSObject.Properties | Where-Object { $_.Name -notlike 'PS*' }
    if (-not $props) { Remove-Item $ov }
  }
  Remove-Item -Force -ErrorAction SilentlyContinue "Registry::$hive\Software\Microsoft\Active Setup\Installed Components\$Guid"
  # Companion Word add-in: its Word key (the ProgId is this project's own), and a per-user
  # COM class only when it points into the install folder.
  $wk = "Registry::$hive\Software\Microsoft\Office\Word\Addins\DhivehiSpeller.Connect"
  if (Test-Path $wk) { Remove-Item -Recurse -Force $wk; "removed $wk" }
  $clsid = "Registry::$hive\Software\Classes\CLSID\{5870369D-956F-4F74-AE69-41A1EA61F28A}"
  $cb = (Get-ItemProperty "$clsid\InprocServer32" -ErrorAction SilentlyContinue).'(default)'
  if ($cb -and ($cb -replace '/', '\').ToLower().Contains($tgt)) {
    foreach ($k in "Registry::$hive\Software\Classes\DhivehiSpeller.Connect", $clsid) {
      if (Test-Path $k) { Remove-Item -Recurse -Force $k; "removed $k" }
    }
  }
}
Get-ChildItem Registry::HKEY_USERS | Where-Object { $_.PSChildName -match '^S-1-5-21-[\d-]+$' } | ForEach-Object { Remove-ForHive $_.Name }
# Profiles whose hive is not loaded: load, clean, unload.
$loaded = @(Get-ChildItem Registry::HKEY_USERS | ForEach-Object PSChildName)
Get-CimInstance Win32_UserProfile | Where-Object { -not $_.Special -and $loaded -notcontains $_.SID -and (Test-Path (Join-Path $_.LocalPath 'NTUSER.DAT')) } | ForEach-Object {
  $tmp = "HKU\dvspell_$($_.SID)"
  & reg.exe load $tmp (Join-Path $_.LocalPath 'NTUSER.DAT') 2>$null | Out-Null
  if ($LASTEXITCODE -eq 0) {
    Remove-ForHive "HKEY_USERS\dvspell_$($_.SID)"
    [gc]::Collect()
    & reg.exe unload $tmp | Out-Null
  }
}
# Windows spell checker provider: only when it points into the install folder.
function Unregister-DvWinSpell([string]$Hive, [string]$Folder) {
  $c = "$($Hive):\SOFTWARE\Classes\CLSID\{1293F93D-24AA-416C-AA0F-061234751878}"
  $p = (Get-ItemProperty "$c\InprocServer32" -ErrorAction SilentlyContinue).'(default)'
  if ($p -and $p.ToLower().Contains($Folder.ToLower())) {
    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $c, "$($Hive):\SOFTWARE\Microsoft\Spelling\Spellers\DhivehiSpeller"
    "removed the Windows spell checker registration ($Hive)"
  }
}
Unregister-DvWinSpell 'HKLM' $Target
# Edge/Chrome policies: only what browser-policy.ps1 recorded as its own.
$bp = Join-Path $Target 'browser-policy.ps1'
if (Test-Path $bp) { & $bp -Remove }
# Old installs only: the logon Run value and the new-Outlook preferences edit of earlier versions.
function Undo-OldOutlookEdit([string[]]$Files) {
  # Older versions edited the new Outlook's WebView2 preferences (Preferences.dvspell.json
  # marker); undo that once, only where Outlook is not running. Nothing is stopped.
  if (Get-Process olk, olkBg -ErrorAction SilentlyContinue) { return }
  Add-Type -AssemblyName System.Web.Extensions
  $ser = New-Object System.Web.Script.Serialization.JavaScriptSerializer
  $ser.MaxJsonLength = [int]::MaxValue
  foreach ($f in $Files) {
    $mf = "$f.dvspell.json"
    if (-not (Test-Path -LiteralPath $mf)) { continue }
    try {
      $m = $ser.DeserializeObject([IO.File]::ReadAllText($mf))
      $p = $ser.DeserializeObject([IO.File]::ReadAllText($f))
      $sc = $p['spellcheck']; $in = $p['intl']
      if ($m['dictionaries'] -and $sc -and $sc['dictionaries']) { $sc['dictionaries'] = [object[]]@($sc['dictionaries'] | Where-Object { "$_" -ne 'dv' }) }
      if ($m['use_spelling_service'] -eq 'created' -and $sc) { [void]$sc.Remove('use_spelling_service') }
      foreach ($k in 'selected_languages', 'accept_languages') {
        if ($in -and $m[$k] -eq 'created' -and $k -eq 'accept_languages') { [void]$in.Remove($k) }
        elseif ($in -and $m[$k] -and $in[$k]) { $in[$k] = (@("$($in[$k])".Split(',') | Where-Object { $_ -and $_ -ne 'dv' })) -join ',' }
      }
      [IO.File]::WriteAllText($f, $ser.Serialize($p), (New-Object System.Text.UTF8Encoding($false)))
      Remove-Item -LiteralPath $mf, "$f.dvspell-backup" -Force -ErrorAction SilentlyContinue
    } catch { Write-Warning "old Outlook edit not undone in ${f}: $($_.Exception.Message)" }
  }
}
Remove-ItemProperty -Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Run' -Name 'DhivehiSpellerOutlook' -ErrorAction SilentlyContinue
Undo-OldOutlookEdit @(Get-CimInstance Win32_UserProfile | Where-Object { -not $_.Special } | ForEach-Object { Join-Path $_.LocalPath 'AppData\Local\Microsoft\Olk\EBWebView\Default\Preferences' })
Remove-Item -Recurse -Force -ErrorAction SilentlyContinue "HKLM:\SOFTWARE\Microsoft\Active Setup\Installed Components\$Guid"
$mcb = (Get-ItemProperty 'HKLM:\SOFTWARE\Classes\CLSID\{5870369D-956F-4F74-AE69-41A1EA61F28A}\InprocServer32' -ErrorAction SilentlyContinue).'(default)'
if ($mcb -and ($mcb -replace '/', '\').ToLower().Contains($tgt)) {
  Remove-Item -Recurse -Force -ErrorAction SilentlyContinue 'HKLM:\SOFTWARE\Classes\CLSID\{5870369D-956F-4F74-AE69-41A1EA61F28A}', 'HKLM:\SOFTWARE\Classes\DhivehiSpeller.Connect'
  'removed machine COM registration of the Word add-in'
}
Set-Location $env:TEMP
Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $Target
if (Test-Path $Target) { Write-Warning "$Target still present (in use? close Word and run again)" } else { "removed $Target" }
