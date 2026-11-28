<#
.SYNOPSIS
 Downloads Tino Didriksen's office speller bridge (office32.dll, office64.dll)
 into an output folder, for the FALLBACK build only.

 The DLLs are not part of this repository and must not be redistributed until
 the licence question is settled (see README). They come from
 https://github.com/TinoDidriksen/spellers (msoffice/win). The script checks
 the Authenticode signature (signer "Tino Didriksen Consult") and, for
 office64.dll, the SHA-256 recorded on 2026-11-28.
#>
param([Parameter(Mandatory)][string]$OutDir)
$ErrorActionPreference = 'Stop'
$base = 'https://raw.githubusercontent.com/TinoDidriksen/spellers/master/msoffice/win'
$known = @{ 'office64.dll' = '43F83CEEB1920A2750D64B60B02315F6B494A48EE6F6F63DD403ED6233595708' }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
foreach ($f in 'office32.dll', 'office64.dll') {
  $dst = Join-Path $OutDir $f
  Invoke-WebRequest -UseBasicParsing -Uri "$base/$f" -OutFile $dst
  $sig = Get-AuthenticodeSignature $dst
  if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch 'Tino Didriksen') {
    Remove-Item $dst
    throw "$f signature check failed: $($sig.Status) $($sig.SignerCertificate.Subject)"
  }
  $h = (Get-FileHash -Algorithm SHA256 $dst).Hash
  if ($known[$f] -and $known[$f] -ne $h) { Write-Warning "$f hash changed upstream: $h" }
  Write-Host "$f  $h  signed by $($sig.SignerCertificate.Subject)"
}
