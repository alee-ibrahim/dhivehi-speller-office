<#
.SYNOPSIS
 Lays out a release in dist\release\: one zip per build, manifest.json (+ manifest.json.minisig
 when a signing key is given) and the MSIs (machine and per-user, per build).

   dhivehi-speller-office-<v>.zip                 x64 program files + data\ (what the updater installs)
   dhivehi-speller-office-<v>-arm64.zip           ARM64 (Arm64EC) program files + the same data\
   manifest.json                                  version; per build the zip size/SHA-256 and the SHA-256
                                                  of every file (x64 at the top level, as updaters before
                                                  0.2.0 read it; ARM64 in the "arm64" section)
   manifest.json.minisig                          minisign signature of manifest.json (release key)
   dhivehi-speller-office-<v>-machine.msi         x64, per-machine (GPO / Intune / SCCM)
   dhivehi-speller-office-<v>-user.msi            x64, per-user, no administrator rights
   dhivehi-speller-office-<v>-arm64-machine.msi   ARM64 (Windows 11 on Arm), per-machine
   dhivehi-speller-office-<v>-arm64-user.msi      ARM64, per-user

 ARM64 build: Microsoft 365 on Windows on Arm runs as Arm64EC (an x64-compatible ABI), and an
 Arm64EC process loads only x64 or Arm64EC DLLs, not classic ARM64 ones. So the ARM64 build is the
 Rust target arm64ec-pc-windows-msvc: the speller runs natively inside Word instead of under x64
 emulation. It is cross-compiled on x64 Windows with Visual Studio's ARM64EC build tools.

 -Arch x64,arm64 (default: both). -ReuseAppFrom <dir>: a folder with the previous release's
 manifest.json and zips; each build's program files are taken from there unchanged when that
 build is in it (a data-only release: the updater then only swaps the word data, no DLL change).
 Signing: the minisign secret key comes from the environment variable MINISIGN_SECRET_KEY (the
 GitHub Actions secret); it is written to a temporary file only for the signing call and deleted.
 Without it the release is unsigned (fine for test builds; the updater will not install it).
 Needs: cargo (mise.toml; for ARM64 also the rustup target arm64ec-pc-windows-msvc and the MSVC
 ARM64EC build tools), minisign, wix 7 (mise.release.toml) for the MSIs (-NoMsi skips them).
#>
param(
  [Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version,
  [ValidateSet('x64', 'arm64')][string[]]$Arch = @('x64', 'arm64'),
  [string]$ReuseAppFrom,
  [switch]$NoBuild,
  [switch]$NoMsi
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$out = Join-Path $root 'dist\release'
Remove-Item -Recurse -Force $out -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $out | Out-Null
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem

$appFiles = 'dvspell64.dll', 'dvspell_addin.dll', 'dvspell-register.exe', 'dvspell-update.exe'
$builds = [ordered]@{
  x64   = @{ Target = $null; Rel = 'target\release'; Zip = "dhivehi-speller-office-$Version.zip"; Wix = 'x64'; Msi = '' }
  arm64 = @{ Target = 'arm64ec-pc-windows-msvc'; Rel = 'target\arm64ec-pc-windows-msvc\release'; Zip = "dhivehi-speller-office-$Version-arm64.zip"; Wix = 'arm64'; Msi = '-arm64' }
}

# The previous release's zips (data-only release), by build.
$prevZip = @{}
if ($ReuseAppFrom) {
  $pm = Get-Content (Join-Path $ReuseAppFrom 'manifest.json') -Raw | ConvertFrom-Json
  if ($pm.zip) { $prevZip.x64 = Join-Path $ReuseAppFrom $pm.zip.name }
  if ($pm.arm64) { $prevZip.arm64 = Join-Path $ReuseAppFrom $pm.arm64.zip.name }
}

# Arm64EC images carry x64's machine type (0x8664) plus CHPE metadata in the load config.
function Test-Arm64EC([string]$path) {
  $b = [IO.File]::ReadAllBytes($path)
  $pe = [BitConverter]::ToInt32($b, 0x3C)
  if ([BitConverter]::ToUInt16($b, $pe + 4) -ne 0x8664) { return $false }
  $opt = $pe + 24
  $lcRva = [BitConverter]::ToUInt32($b, $opt + 112 + 80)
  $nsec = [BitConverter]::ToUInt16($b, $pe + 6)
  $sec = $opt + [BitConverter]::ToUInt16($b, $pe + 20)
  for ($i = 0; $i -lt $nsec; $i++) {
    $s = $sec + 40 * $i
    $va = [BitConverter]::ToUInt32($b, $s + 12); $rs = [BitConverter]::ToUInt32($b, $s + 16)
    if ($lcRva -ge $va -and $lcRva -lt $va + $rs) {
      $off = $lcRva - $va + [BitConverter]::ToUInt32($b, $s + 20)
      return ([BitConverter]::ToUInt32($b, $off) -ge 0xD0) -and ([BitConverter]::ToUInt64($b, $off + 0xC8) -ne 0)
    }
  }
  $false
}

$sections = [ordered]@{}
foreach ($a in $Arch) {
  $bd = $builds[$a]
  $stage = Join-Path $out "stage-$a"
  New-Item -ItemType Directory -Force (Join-Path $stage 'data') | Out-Null
  if ($prevZip[$a]) {
    $z = [IO.Compression.ZipFile]::OpenRead((Resolve-Path $prevZip[$a]))
    try {
      foreach ($e in $z.Entries) {
        $n = $e.FullName -replace '\\', '/'
        if ($n -notlike 'data/*' -and $n -notlike '*/') { [IO.Compression.ZipFileExtensions]::ExtractToFile($e, (Join-Path $stage $n)) }
      }
    } finally { $z.Dispose() }
    Write-Host "$($a): program files reused from $($prevZip[$a])"
  } else {
    if (-not $NoBuild) {
      Push-Location $root
      try {
        if ($bd.Target) {
          mise exec -- cargo build --release --target $bd.Target -p dvspell-office -p dvspell-addin -p dvspell-register -p dvspell-update
        } else {
          mise exec -- cargo build --release
        }
        if ($LASTEXITCODE) { throw "cargo build ($a) failed" }
      } finally { Pop-Location }
    }
    $rel = Join-Path $root $bd.Rel
    Copy-Item ($appFiles | ForEach-Object { Join-Path $rel $_ }) $stage
    Copy-Item (Join-Path $root 'LICENSE'), (Join-Path $root 'data\NOTICE.md') $stage
  }
  if ($a -eq 'arm64') {
    foreach ($f in $appFiles) { if (-not (Test-Arm64EC (Join-Path $stage $f))) { throw "$f is not an Arm64EC image" } }
    Write-Host 'arm64: all program files are Arm64EC images'
  }
  Copy-Item (Join-Path $root 'data\thaana-vocab.tsv.gz'), (Join-Path $root 'data\dv-speller.json.gz'),
    (Join-Path $root 'data\thikijehi-required.tsv'), (Join-Path $root 'data\dba-spelling.tsv'),
    (Join-Path $root 'data\extra-words.txt') (Join-Path $stage 'data')

  $zip = Join-Path $out $bd.Zip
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
  $sections[$a] = [ordered]@{
    zip   = [ordered]@{ name = $bd.Zip; size = (Get-Item $zip).Length; sha256 = (Get-FileHash -Algorithm SHA256 $zip).Hash.ToLower() }
    files = $files
  }
  Remove-Item -Recurse -Force $stage
}

# x64 at the top level (updaters before 0.2.0 read only that), other builds in their own section.
$manifest = [ordered]@{ product = 'dhivehi-speller-office'; version = $Version }
if ($sections.Contains('x64')) { $manifest.zip = $sections.x64.zip; $manifest.files = $sections.x64.files }
foreach ($a in @($sections.Keys)) { if ($a -ne 'x64') { $manifest[$a] = $sections[$a] } }
$mf = Join-Path $out 'manifest.json'
[IO.File]::WriteAllText($mf, ($manifest | ConvertTo-Json -Depth 6), (New-Object Text.UTF8Encoding($false)))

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
  foreach ($a in @($sections.Keys)) {
    $bd = $builds[$a]
    $payload = Join-Path $out "msi-payload-$a"
    New-Item -ItemType Directory -Force $payload | Out-Null
    # The MSI runs this build's own updater (Arm64EC on ARM64), which installs this build's zip.
    $z = [IO.Compression.ZipFile]::OpenRead((Join-Path $out $bd.Zip))
    try { [IO.Compression.ZipFileExtensions]::ExtractToFile($z.GetEntry('dvspell-update.exe'), (Join-Path $payload 'dvspell-update.exe')) } finally { $z.Dispose() }
    Copy-Item $mf, (Join-Path $out $bd.Zip) $payload
    if ($signed) { Copy-Item "$mf.minisig" $payload }
    foreach ($scope in 'machine', 'user') {
      $msi = Join-Path $out "dhivehi-speller-office-$Version$($bd.Msi)-$scope.msi"
      & wix build -acceptEula wix7 -arch $bd.Wix -d "Version=$Version" -d "Scope=$scope" -d "PayloadDir=$payload" -d "ZipName=$($bd.Zip)" `
        -d "HasSig=$(if ($signed) { 'yes' } else { 'no' })" -pdbtype none -o $msi (Join-Path $PSScriptRoot 'wix\Product.wxs')
      if ($LASTEXITCODE) { throw "wix build ($a $scope) failed" }
    }
    Remove-Item -Recurse -Force $payload
  }
}
Get-ChildItem $out | ForEach-Object { '{0,12:N0}  {1}' -f $_.Length, $_.Name }
