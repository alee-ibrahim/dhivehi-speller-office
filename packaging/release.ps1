<#
.SYNOPSIS
 Lays out a release in dist\release\: the zip, manifest.json (+ manifest.json.minisig when a
 signing key is given) and the two MSIs (machine and per-user).

   dhivehi-speller-office-<v>.zip           program files + data\ (what the updater installs)
   manifest.json                            version, zip size/SHA-256, SHA-256 of every file
   manifest.json.minisig                    minisign signature of manifest.json (release key)
   dhivehi-speller-office-<v>-machine.msi   per-machine (GPO / Intune / SCCM)
   dhivehi-speller-office-<v>-user.msi      per-user, no administrator rights

 -ReuseAppFrom <zip>: take the program files from an earlier release zip instead of this build
 (a data-only release: the updater then only swaps the word data, no DLL change).
 Signing: the minisign secret key comes from the environment variable MINISIGN_SECRET_KEY (the
 GitHub Actions secret); it is written to a temporary file only for the signing call and deleted.
 Without it the release is unsigned (fine for test builds; the updater will not install it).
 Needs: cargo (mise.toml), minisign, wix 7 (mise.release.toml) for the MSIs (-NoMsi skips them).
#>
param(
  [Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version,
  [string]$ReuseAppFrom,
  [switch]$NoBuild,
  [switch]$NoMsi
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$out = Join-Path $root 'dist\release'
$stage = Join-Path $out 'stage'
Remove-Item -Recurse -Force $out -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force (Join-Path $stage 'data') | Out-Null

$appFiles = 'dvspell64.dll', 'dvspell_addin.dll', 'dvspell-register.exe', 'dvspell-update.exe'
if ($ReuseAppFrom) {
  Add-Type -AssemblyName System.IO.Compression.FileSystem
  $z = [IO.Compression.ZipFile]::OpenRead((Resolve-Path $ReuseAppFrom))
  try {
    foreach ($e in $z.Entries) {
      $n = $e.FullName -replace '\\', '/'
      if ($n -notlike 'data/*' -and $n -notlike '*/') { [IO.Compression.ZipFileExtensions]::ExtractToFile($e, (Join-Path $stage $n)) }
    }
  } finally { $z.Dispose() }
  Write-Host "program files reused from $ReuseAppFrom"
} else {
  if (-not $NoBuild) {
    Push-Location $root
    try { mise exec -- cargo build --release; if ($LASTEXITCODE) { throw 'cargo build failed' } } finally { Pop-Location }
  }
  $rel = Join-Path $root 'target\release'
  Copy-Item ($appFiles | ForEach-Object { Join-Path $rel $_ }) $stage
  Copy-Item (Join-Path $root 'LICENSE'), (Join-Path $root 'data\NOTICE.md') $stage
}
Copy-Item (Join-Path $root 'data\thaana-vocab.tsv.gz'), (Join-Path $root 'data\dv-speller.json.gz'),
  (Join-Path $root 'data\thikijehi-required.tsv'), (Join-Path $root 'data\dba-spelling.tsv'),
  (Join-Path $root 'data\extra-words.txt') (Join-Path $stage 'data')

$name = "dhivehi-speller-office-$Version"
$zip = Join-Path $out "$name.zip"
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
$fs = [IO.File]::Open($zip, 'CreateNew')
$za = New-Object IO.Compression.ZipArchive($fs, [IO.Compression.ZipArchiveMode]::Create)
$files = [ordered]@{}
try {
  foreach ($f in Get-ChildItem -Recurse -File $stage | Sort-Object FullName) {
    $n = $f.FullName.Substring($stage.Length + 1) -replace '\\', '/'
    [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($za, $f.FullName, $n, [IO.Compression.CompressionLevel]::Optimal)
    $files[$n] = (Get-FileHash -Algorithm SHA256 $f.FullName).Hash.ToLower()
  }
} finally { $za.Dispose(); $fs.Dispose() }

$manifest = [ordered]@{
  product = 'dhivehi-speller-office'
  version = $Version
  zip = [ordered]@{ name = "$name.zip"; size = (Get-Item $zip).Length; sha256 = (Get-FileHash -Algorithm SHA256 $zip).Hash.ToLower() }
  files = $files
}
$mf = Join-Path $out 'manifest.json'
[IO.File]::WriteAllText($mf, ($manifest | ConvertTo-Json -Depth 4), (New-Object Text.UTF8Encoding($false)))

$signed = $false
if ($env:MINISIGN_SECRET_KEY) {
  $tmp = Join-Path ([IO.Path]::GetTempPath()) ([IO.Path]::GetRandomFileName())
  try {
    [IO.File]::WriteAllText($tmp, $env:MINISIGN_SECRET_KEY.Trim() + "`n")
    & minisign -S -s $tmp -m $mf -t "dhivehi-speller-office $Version" | Out-Null
    if ($LASTEXITCODE) { throw 'minisign failed' }
  } finally { Remove-Item -Force $tmp -ErrorAction SilentlyContinue }
  & minisign -V -p (Join-Path $PSScriptRoot 'minisign.pub') -m $mf | Out-Null
  if ($LASTEXITCODE) { throw 'the signature does not verify with packaging\minisign.pub: wrong secret key?' }
  $signed = $true
  Write-Host 'manifest signed and verified'
} else {
  Write-Warning 'MINISIGN_SECRET_KEY not set: manifest NOT signed (the updater will not install this release)'
}

if (-not $NoMsi) {
  $payload = Join-Path $out 'msi-payload'
  New-Item -ItemType Directory -Force $payload | Out-Null
  Copy-Item (Join-Path $stage 'dvspell-update.exe'), $mf, $zip $payload
  if ($signed) { Copy-Item "$mf.minisig" $payload }
  foreach ($scope in 'machine', 'user') {
    $msi = Join-Path $out "$name-$scope.msi"
    & wix build -acceptEula wix7 -arch x64 -d "Version=$Version" -d "Scope=$scope" -d "PayloadDir=$payload" -d "ZipName=$name.zip" `
      -d "HasSig=$(if ($signed) { 'yes' } else { 'no' })" -pdbtype none -o $msi (Join-Path $PSScriptRoot 'wix\Product.wxs')
    if ($LASTEXITCODE) { throw "wix build ($scope) failed" }
  }
  Remove-Item -Recurse -Force $payload
}
Remove-Item -Recurse -Force $stage
Get-ChildItem $out | ForEach-Object { '{0,12:N0}  {1}' -f $_.Length, $_.Name }
