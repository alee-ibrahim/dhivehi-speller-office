<#
 Runs ON the test PC (over remoting), after install.ps1, in its own hidden Word.
 Checks the companion add-in on documents built in memory (Word started
 through automation in a remoting session cannot open or save files):
  - noproof: Thaana lines (with typos) and an English line, all marked
    "Do not check spelling", document unmodified -> after the fix the Thaana
    typos are flagged, the English line is still unchecked, still unmodified;
  - hidden:  "Hide spelling errors" set -> turned back off, still unmodified;
  - tracked: Track Changes on -> no revision created, Track Changes still on;
  - long (long.txt in -Dir, optional): fix time and full-check time.
 The fix is the one Word runs on open/new/switch, called directly through the
 add-in's FixDocument; the add-in's own log shows the events firing.
 -Dir holds typos.txt (and optionally long.txt), UTF-8, one paragraph per line.
#>
param([Parameter(Mandatory)][string]$Dir)
$ErrorActionPreference = 'Continue'
$out = [ordered]@{ time = (Get-Date).ToString('s') }
function Read-Lines($f) { @([IO.File]::ReadAllLines((Join-Path $Dir $f), [Text.Encoding]::UTF8) | Where-Object { $_.Trim() }) }
# COM activation of the add-in class, in a child process so this one does not keep the DLL loaded.
$out.com_activation = (& powershell.exe -NoProfile -Command "try { `$o = New-Object -ComObject DhivehiSpeller.Connect; 'ok' } catch { 'FAILED: ' + `$_.Exception.Message }") -join ' '
$pre = @(Get-Process WINWORD -EA SilentlyContinue | ForEach-Object Id)
$w = $null
$mine = @()
$script:step = 'start'
try {
  $w = New-Object -ComObject Word.Application
  $mine = @(Get-Process WINWORD -EA SilentlyContinue | Where-Object { $pre -notcontains $_.Id } | ForEach-Object Id)
  $w.Visible = $false; $w.DisplayAlerts = 0
  $a = $w.COMAddIns.Item('DhivehiSpeller.Connect')
  $out.addin = "connect=$($a.Connect)"
  $out.loadbehavior = (Get-ItemProperty 'HKCU:\Software\Microsoft\Office\Word\Addins\DhivehiSpeller.Connect' -EA SilentlyContinue).LoadBehavior
  $fixer = $a.Object
  $typos = Read-Lines 'typos.txt'

  function New-Case([string[]]$thaana, [bool]$english, [scriptblock]$prep) {
    $d = $w.Documents.Add()
    $text = $thaana -join "`r"
    if ($english) { $text += "`rAn English line with a tpyo." }
    $d.Range().Text = $text
    $r = $d.Range(); $r.LanguageIDOther = 1125; $r.NoProofing = $false
    if ($english) { $e = $d.Paragraphs.Item($d.Paragraphs.Count).Range; $e.LanguageID = 1033; $e.LanguageIDOther = 1033 }
    & $prep $d
    $d.Saved = $true
    $d
  }
  function Measure-Case($d, [bool]$english) {
    $n = $d.Paragraphs.Count
    $last = if ($english) { $n - 1 } else { $n }
    $th = $d.Range(0, $d.Paragraphs.Item($last).Range.End)
    $res = [ordered]@{ saved_before = $d.Saved }
    $t0 = Get-Date
    $res.fixed_ranges = $fixer.FixDocument($d)
    $res.fix_ms = [int]((Get-Date) - $t0).TotalMilliseconds
    $res.saved_after = $d.Saved
    $res.show_spelling_errors = $d.ShowSpellingErrors
    $res.thaana_noproofing = $th.NoProofing
    $res.thaana_lang_other = $th.LanguageIDOther
    if ($english) { $res.english_noproofing = $d.Paragraphs.Item($n).Range.NoProofing }
    $res.revisions = $d.Revisions.Count
    $res.track_revisions = $d.TrackRevisions
    $res
  }

  $script:step = 'noproof'
  $d = New-Case $typos $true { param($d) $d.Range().NoProofing = $true }
  $res = Measure-Case $d $true
  $errs = $d.Range().SpellingErrors; $res.errors = @(for ($i = 1; $i -le $errs.Count; $i++) { $errs.Item($i).Text })
  $out.noproof = $res; $d.Close(0)

  $script:step = 'hidden'
  $d = New-Case $typos $true { param($d) $d.ShowSpellingErrors = $false }
  $out.hidden = Measure-Case $d $true; $d.Close(0)

  $script:step = 'tracked'
  $d = New-Case $typos $true { param($d) $d.Range().NoProofing = $true; $d.TrackRevisions = $true }
  $out.tracked = Measure-Case $d $true; $d.Close(0)

  if (Test-Path (Join-Path $Dir 'long.txt')) {
    $script:step = 'long'
    $d = New-Case (Read-Lines 'long.txt') $false { param($d) $d.Range().NoProofing = $true }
    $res = Measure-Case $d $false
    $res.pages = $d.ComputeStatistics(2)
    $t0 = Get-Date
    $res.errors = $d.Range().SpellingErrors.Count
    $res.check_ms = [int]((Get-Date) - $t0).TotalMilliseconds
    $out.long = $res; $d.Close(0)
  }
} catch { $out.error = "$($script:step): $($_.Exception.Message)" }
finally { if ($w) { try { $w.Quit(0) } catch {}; [void][Runtime.InteropServices.Marshal]::ReleaseComObject($w) } }
[GC]::Collect(); [GC]::WaitForPendingFinalizers(); Start-Sleep -Seconds 2
foreach ($id in $mine) { $p = Get-CimInstance Win32_Process -Filter "ProcessId=$id"; if ($p -and $p.SessionId -eq 0 -and $p.CommandLine -match '/Automation') { Stop-Process -Id $id -Force } }
$out | ConvertTo-Json -Depth 5
