# Downloads the prebuilt PDFium DLL for Windows into vendor\pdfium\.
#
#   scripts\fetch-pdfium.ps1             # x64
#   scripts\fetch-pdfium.ps1 -Arch arm64
#
# The PDFium build is pinned to match the `pdfium_*` feature of pdfium-render in
# crates/feuillet-core/Cargo.toml. Bump both together.
param([ValidateSet("x64", "arm64", "x86")][string]$Arch = "x64")
$ErrorActionPreference = "Stop"

$PdfiumBuild = "8179"
$Url = "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F$PdfiumBuild/pdfium-win-$Arch.tgz"

$Root = Split-Path -Parent $PSScriptRoot
$Dest = Join-Path $Root "vendor\pdfium"
$Stamp = Join-Path $Dest ".build"

if ((Test-Path (Join-Path $Dest "pdfium.dll")) -and (Test-Path $Stamp) -and ((Get-Content $Stamp) -eq "$PdfiumBuild-win-$Arch")) {
  Write-Host "PDFium $PdfiumBuild (win-$Arch) already in vendor\pdfium"
  exit 0
}

$Tmp = Join-Path ([System.IO.Path]::GetTempPath()) ([System.Guid]::NewGuid())
New-Item -ItemType Directory -Path $Tmp | Out-Null
try {
  Write-Host "Downloading PDFium $PdfiumBuild for win-$Arch..."
  Invoke-WebRequest -Uri $Url -OutFile (Join-Path $Tmp "pdfium.tgz")
  tar -xzf (Join-Path $Tmp "pdfium.tgz") -C $Tmp

  if (Test-Path $Dest) { Remove-Item -Recurse -Force $Dest }
  New-Item -ItemType Directory -Path $Dest | Out-Null
  Copy-Item (Join-Path $Tmp "bin\pdfium.dll") (Join-Path $Dest "pdfium.dll")
  Copy-Item (Join-Path $Tmp "LICENSE") (Join-Path $Dest "LICENSE")
  Set-Content -Path $Stamp -Value "$PdfiumBuild-win-$Arch"
  Write-Host "PDFium installed: vendor\pdfium\pdfium.dll"
}
finally {
  Remove-Item -Recurse -Force $Tmp
}
