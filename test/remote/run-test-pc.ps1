<#
.SYNOPSIS
 End-to-end Word test on a test PC over PowerShell remoting, then a full undo.

   run-test-pc.ps1 -Computer <test-pc> [-Variant ours|bridge|both] [-IgnoreActivity]

 Requirements: WinRM enabled on the test PC (enable it yourself, and turn it
 off afterwards), an account that is a local administrator there, 64-bit Word
 installed, and `packaging\build.ps1` run first (dist\ present).

 Steps:
  1. read-only activity check: stops if Word is running or the console is
     unlocked (someone may be using the PC), unless -IgnoreActivity;
  2. copy dist\ and test\remote\data to C:\ProgramData\DvSpellerTest;
  3. install.ps1 (Program Files + Active Setup + HKCU for the remoting user);
  4. wordtest.ps1 in its own hidden Word: a trace run (every speller call
     logged), then a timing run and hostile input;
  5. uninstall.ps1, remove the test folder, verify nothing is left.
 Optional extra text in test\remote\data: clean.txt (clean text, expected to
 get almost no flags) and long.txt (a long document for latency), UTF-8, one
 paragraph per line.
#>
param(
  [Parameter(Mandatory)][string]$Computer,
  [ValidateSet('ours', 'bridge', 'both')][string]$Variant = 'both',
  [string]$OutDir = (Join-Path (Get-Location) 'results'),
  [switch]$IgnoreActivity
)
$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
New-Item -ItemType Directory -Force $OutDir | Out-Null
function Log($m) { $l = "$(Get-Date -Format HH:mm:ss) $m"; Write-Host $l; Add-Content -Encoding UTF8 (Join-Path $OutDir 'run.log') $l }

# 1. activity check (read-only)
$cim = New-CimSession -ComputerName $Computer -SessionOption (New-CimSessionOption -Protocol Dcom)
$procs = Get-CimInstance -CimSession $cim Win32_Process
$locked = [bool]($procs | Where-Object Name -eq 'LogonUI.exe')
$word = @($procs | Where-Object Name -eq 'WINWORD.EXE')
Remove-CimSession $cim
Log "activity: locked=$locked winword=$($word.Count)"
if (-not $IgnoreActivity -and ($word.Count -or -not $locked)) { Log 'PC looks in use: stopping before any change.'; return }

$s = New-PSSession -ComputerName $Computer
# Script files may be blocked by policy: allow them for this session's process only.
Invoke-Command $s { Set-ExecutionPolicy -Scope Process -ExecutionPolicy Bypass -Force }
$remote = 'C:\ProgramData\DvSpellerTest'
$pf = 'C:\Program Files\Dhivehi Speller'
try {
  Invoke-Command $s { param($r) New-Item -ItemType Directory -Force $r, "$r\data" | Out-Null } -ArgumentList $remote
  Copy-Item -ToSession $s -Recurse -Force "$root\dist\*" $remote
  Copy-Item -ToSession $s -Force "$PSScriptRoot\data\*" "$remote\data"
  Copy-Item -ToSession $s -Force "$PSScriptRoot\wordtest.ps1", "$root\target\release\dvspell-tool.exe" $remote
  $variants = if ($Variant -eq 'both') { 'ours', 'bridge' } else { , $Variant }
  foreach ($v in $variants) {
    $pkg = if ($v -eq 'ours') { 'DhivehiSpeller' } else { 'DhivehiSpeller-bridge' }
    Log "== $($v): install"
    Invoke-Command $s { param($r, $p) & "$r\$p\install.ps1" } -ArgumentList $remote, $pkg | ForEach-Object { Log "  $_" }
    # trace run: trace.on names the log folder
    Invoke-Command $s { param($pf, $r) foreach ($d in $pf, "$pf\backend") { if (Test-Path $d) { Set-Content -Path "$d\trace.on" -Value "$r\trace" } } } -ArgumentList $pf, $remote
    $j = Invoke-Command $s { param($r) & "$r\wordtest.ps1" -Dir "$r\data" -Label 'trace' -SkipLong } -ArgumentList $remote
    $j | Set-Content -Encoding UTF8 (Join-Path $OutDir "$v-trace.json")
    Invoke-Command $s { param($r) Get-ChildItem "$r\trace" -File -EA SilentlyContinue | ForEach-Object { "#### $($_.Name)"; Get-Content -Raw -Encoding UTF8 $_.FullName }; Remove-Item -Recurse -Force -EA SilentlyContinue "$r\trace" } -ArgumentList $remote |
      Set-Content -Encoding UTF8 (Join-Path $OutDir "$v-speller-trace.log")
    # timing + hostile input, trace off
    Invoke-Command $s { param($pf) Remove-Item -Force -EA SilentlyContinue "$pf\trace.on", "$pf\backend\trace.on" } -ArgumentList $pf
    $j = Invoke-Command $s { param($r) & "$r\wordtest.ps1" -Dir "$r\data" -Label 'timing' -Abuse } -ArgumentList $remote
    $j | Set-Content -Encoding UTF8 (Join-Path $OutDir "$v-timing.json"); Log '  timing run done'
    if ($v -eq 'ours') {
      Invoke-Command $s { param($r, $pf) & "$r\dvspell-tool.exe" dll "$pf\dvspell64.dll" 2>&1 } -ArgumentList $remote, $pf | Set-Content -Encoding UTF8 (Join-Path $OutDir 'ours-dll-direct.txt')
    }
    Log "== $($v): uninstall"
    Invoke-Command $s { param($pf) & "$pf\uninstall.ps1" } -ArgumentList $pf | ForEach-Object { Log "  $_" }
  }
} finally {
  try {
    $v = Invoke-Command $s {
      param($r, $pf)
      Get-Process WINWORD, dv-speller -EA SilentlyContinue | Where-Object { $_.SessionId -eq 0 } | Stop-Process -Force -EA SilentlyContinue
      if (Test-Path "$pf\uninstall.ps1") { & "$pf\uninstall.ps1" | Out-Null }
      Set-Location $env:TEMP
      Remove-Item -Recurse -Force -EA SilentlyContinue $r
      $dis = 'HKCU:\Software\Microsoft\Office\16.0\Word\Resiliency\DisabledItems'
      [ordered]@{
        program_files = Test-Path $pf
        test_folder = Test-Path $r
        hkcu_override = Test-Path 'HKCU:\Software\Microsoft\Shared Tools\Proofing Tools\1.0\Override\dv-MV'
        active_setup = Test-Path 'HKLM:\SOFTWARE\Microsoft\Active Setup\Installed Components\{64E3FEC7-9E73-412D-B3DA-C3746946D7FD}'
        disabled_items = @(if (Test-Path $dis) { (Get-Item $dis).Property })
        processes = @(Get-Process WINWORD, dv-speller -EA SilentlyContinue | Where-Object { $_.SessionId -eq 0 } | ForEach-Object { "$($_.Name)/$($_.Id)" })
      } | ConvertTo-Json -Compress
    } -ArgumentList $remote, $pf
    Log "undo check: $v"
  } catch { Log "undo check failed: $($_.Exception.Message)" }
  Remove-PSSession $s
  Log 'done; remember to turn WinRM off on the test PC if you enabled it for this'
}
