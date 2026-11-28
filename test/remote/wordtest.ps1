<#
 Runs ON the test PC (over WinRM, as the test user). Starts its own hidden
 Word (never touches an existing one), writes Divehi-tagged text, reads
 Word's spelling errors and suggestions, and reports JSON.

   -Dir    folder with typos.txt and abuse.txt, optionally clean.txt and long.txt
           (UTF-8, one paragraph per line)
   -Label  free text for the report
#>
param([Parameter(Mandatory)][string]$Dir, [string]$Label = 'test', [switch]$SkipLong, [switch]$Abuse)
$ErrorActionPreference = 'Continue'
$out = [ordered]@{ label = $Label; time = (Get-Date).ToString('s') }
function Read-Lines($f) { @([IO.File]::ReadAllLines((Join-Path $Dir $f), [Text.Encoding]::UTF8) | Where-Object { $_.Trim() }) }
function New-DvDoc($w, [string[]]$paras) {
  $d = $w.Documents.Add()
  $d.Range().Text = ($paras -join "`r")
  $r = $d.Range(); $r.LanguageID = 1125; $r.LanguageIDOther = 1125; $r.NoProofing = $false
  $d.SpellingChecked = $false
  $d
}
function Get-Errors($d, [int]$maxSugg = 0) {
  $e = $d.Range().SpellingErrors
  @(for ($i = 1; $i -le $e.Count; $i++) {
      $x = $e.Item($i)
      $s = ''
      if ($maxSugg) { try { $g = $x.GetSpellingSuggestions(); $s = @(for ($j = 1; $j -le [Math]::Min($g.Count, $maxSugg); $j++) { $g.Item($j).Name }) -join ' / ' } catch { $s = "ERR $($_.Exception.Message)" } }
      [pscustomobject]@{ start = $x.Start; end = $x.End; text = $x.Text; sugg = $s }
    })
}
$pre = @(Get-Process WINWORD -EA SilentlyContinue | ForEach-Object Id)
$w = $null
try {
  $w = New-Object -ComObject Word.Application
  $mine = @(Get-Process WINWORD -EA SilentlyContinue | Where-Object { $pre -notcontains $_.Id } | ForEach-Object Id)
  $out.my_winword = $mine -join ','
  $w.Visible = $false; $w.DisplayAlerts = 0; try { $w.CheckLanguage = $false } catch {}
  $out.word = "$($w.Version) build $($w.Build)"

  # 1. the user's four typos, each in a sentence, plus the right words
  $t0 = Get-Date
  $d = New-DvDoc $w (Read-Lines 'typos.txt')
  $out.typos = Get-Errors $d 3
  $out.typos_ms = [int]((Get-Date) - $t0).TotalMilliseconds
  $d.Close(0)

  # 2. clean text (optional)
  if (Test-Path (Join-Path $Dir 'clean.txt')) {
  $paras = Read-Lines 'clean.txt'
  $d = New-DvDoc $w $paras
  $t0 = Get-Date
  $errs = Get-Errors $d 0
  $out.clean_ms = [int]((Get-Date) - $t0).TotalMilliseconds
  $out.clean_words = $d.Words.Count
  $out.clean_errors = @($errs | ForEach-Object text)
  $d.Close(0)
  }

  # 3. a long document: latency of a full check
  if (-not $SkipLong -and (Test-Path (Join-Path $Dir 'long.txt'))) {
    $paras = Read-Lines 'long.txt'
    $d = New-DvDoc $w $paras
    $out.long_pages = $d.ComputeStatistics(2)
    $out.long_words = $d.ComputeStatistics(0)
    $t0 = Get-Date
    $n = $d.Range().SpellingErrors.Count
    $out.long_check_ms = [int]((Get-Date) - $t0).TotalMilliseconds
    $out.long_errors = $n
    # typing latency: insert a typo mid-document, re-check that paragraph only
    $p = $d.Paragraphs.Item([int]($d.Paragraphs.Count / 2)).Range
    $t0 = Get-Date
    $p.InsertBefore([string]([char]0x0789) + [char]0x07A8 + [char]0x0786 + [char]0x0790 + [char]0x0782 + [char]0x07B0 + ' ')
    $m = $p.SpellingErrors.Count
    $out.edit_recheck_ms = [int]((Get-Date) - $t0).TotalMilliseconds
    $out.edit_recheck_errors = $m
    $d.Close(0)
  }

  # 4. hostile input: Word must keep working
  if ($Abuse) {
    $cases = @([IO.File]::ReadAllLines((Join-Path $Dir 'abuse.txt'), [Text.Encoding]::UTF8))
    $res = @()
    foreach ($c in $cases) {
      $t0 = Get-Date
      try { $d = New-DvDoc $w @($c); $n = $d.Range().SpellingErrors.Count; $d.Close(0); $res += "ok len=$($c.Length) errors=$n $([int]((Get-Date) - $t0).TotalMilliseconds)ms" }
      catch { $res += "EXC len=$($c.Length): $($_.Exception.Message)" }
    }
    $out.abuse = $res
    $out.word_alive_after_abuse = [bool](Get-Process -Id $mine[0] -EA SilentlyContinue)
  }
} catch {
  $out.error = $_.Exception.Message
} finally {
  if ($w) { try { $w.Quit(0) } catch {}; [void][Runtime.InteropServices.Marshal]::ReleaseComObject($w) }
}
[GC]::Collect(); [GC]::WaitForPendingFinalizers()
Start-Sleep -Seconds 2
foreach ($id in $mine) {
  $p = Get-CimInstance Win32_Process -Filter "ProcessId=$id"
  if ($p -and $p.SessionId -eq 0 -and $p.CommandLine -match '/Automation') { Stop-Process -Id $id -Force; $out.killed_own_winword += "$id " }
}
$out.backend_procs = @(Get-CimInstance Win32_Process -Filter "Name='dv-speller.exe'" | ForEach-Object { "$($_.ProcessId)" })
$dis = 'HKCU:\Software\Microsoft\Office\16.0\Word\Resiliency\DisabledItems'
$out.disabled_items = @(if (Test-Path $dis) { (Get-Item $dis).Property })
$out | ConvertTo-Json -Depth 5
