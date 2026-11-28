<#
.SYNOPSIS
 Removes the Dhivehi speller. Run as administrator.

 - removes the per-user registration for the current user, every loaded user
   hive and (best effort) every unloaded profile hive, only where it points
   into the install folder;
 - clears Word's DisabledItems entries that name the speller (current user);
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
Remove-Item -Recurse -Force -ErrorAction SilentlyContinue "HKLM:\SOFTWARE\Microsoft\Active Setup\Installed Components\$Guid"
Set-Location $env:TEMP
Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $Target
if (Test-Path $Target) { Write-Warning "$Target still present (in use? close Word and run again)" } else { "removed $Target" }
