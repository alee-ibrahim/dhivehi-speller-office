<#
.SYNOPSIS
 Undoes install-user.ps1: removes the current user's registration (and Word's
 disabled-add-in entries for the speller), then the files. Close Word first,
 or the DLL stays in use and the folder cannot be deleted.
#>
param([string]$Target = (Join-Path $env:LOCALAPPDATA 'Programs\DhivehiSpeller'))
$reg = Join-Path $Target 'dvspell-register.exe'
if (Test-Path $reg) { & $reg --remove }
# Windows spell checker provider: only when it points into the install folder.
function Unregister-DvWinSpell([string]$Hive, [string]$Folder) {
  $c = "$($Hive):\SOFTWARE\Classes\CLSID\{1293F93D-24AA-416C-AA0F-061234751878}"
  $p = (Get-ItemProperty "$c\InprocServer32" -ErrorAction SilentlyContinue).'(default)'
  if ($p -and $p.ToLower().Contains($Folder.ToLower())) {
    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $c, "$($Hive):\SOFTWARE\Microsoft\Spelling\Spellers\DhivehiSpeller"
    "removed the Windows spell checker registration ($Hive)"
  }
}
Unregister-DvWinSpell 'HKCU' $Target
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
Remove-ItemProperty -Path 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Run' -Name 'DhivehiSpellerOutlook' -ErrorAction SilentlyContinue
Undo-OldOutlookEdit (Join-Path $env:LOCALAPPDATA 'Microsoft\Olk\EBWebView\Default\Preferences')
Set-Location $env:TEMP
Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $Target
if (Test-Path $Target) { Write-Warning "$Target is in use: close Word and run this again." } else { "removed $Target" }
