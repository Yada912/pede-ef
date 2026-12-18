param(
    [string]$Version = "0.4.0",
    [string]$ExePath = "target\release\pede-ef.exe",
    [string]$PdfiumPath = "vendor\pdfium\pdfium.dll",
    [string]$OutDir = "dist"
)

$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$ResolvedExe = if ([System.IO.Path]::IsPathRooted($ExePath)) { $ExePath } else { Join-Path $Root $ExePath }
$ResolvedPdfium = if ([System.IO.Path]::IsPathRooted($PdfiumPath)) { $PdfiumPath } else { Join-Path $Root $PdfiumPath }
$ResolvedOut = if ([System.IO.Path]::IsPathRooted($OutDir)) { $OutDir } else { Join-Path $Root $OutDir }

if (-not (Test-Path $ResolvedExe)) {
    throw "Release binary not found at $ResolvedExe. Run 'cargo build --release -p pede-ef-app' first."
}

if (Test-Path $ResolvedOut) {
    Remove-Item -Path $ResolvedOut -Recurse -Force -ErrorAction SilentlyContinue
}
New-Item -ItemType Directory -Force -Path $ResolvedOut | Out-Null

$StageRoot = Join-Path $ResolvedOut "_stage"
New-Item -ItemType Directory -Force -Path $StageRoot | Out-Null

$PortableQuickstart = @"
pede-ef v$Version - Portable Quickstart
======================================

Zero-install, USB-ready PDF Editor & MCP Server.
No registry keys or %APPDATA% folders are required.

1. GUI Mode:
   - Double-click pede-ef.exe (or drag any .pdf / .pedeef onto it).
   - Portable settings (themes/, mods/, workspace_layout.json, display_prefs.json,
     shortcuts.json, pdfium.dll) are automatically loaded from the folder containing pede-ef.exe.

2. CLI Usage:
   pede-ef.exe [optional-file.pdf] [--theme themes\light.json]

3. MCP Server Mode (AI Agents - stdio JSON-RPC):
   pede-ef.exe --mcp

4. Wireframe Fallback (Standalone Lite):
   If pdfium.dll is not next to pede-ef.exe, the structural Rust wireframe renderer
   still runs cleanly. Run scripts\fetch-pdfium.ps1 (or set PEDE_EF_PDFIUM_PATH)
   to enable full PDFium rendering and object-level visual editing.
"@

function New-CleanZip([string]$SourceDir, [string]$ZipPath) {
    if (Test-Path $ZipPath) {
        Remove-Item -Path $ZipPath -Force
    }
    Compress-Archive -Path (Join-Path $SourceDir "*") -DestinationPath $ZipPath -CompressionLevel Optimal
}

$CreatedZips = @()

# 1. Portable Full Edition (Recommended for GUI + Full PDFium + Themes + Mods)
$FullName = "pede-ef-v$Version-windows-x64-portable-full"
$FullDir = Join-Path $StageRoot $FullName
New-Item -ItemType Directory -Force -Path $FullDir | Out-Null
Copy-Item $ResolvedExe (Join-Path $FullDir "pede-ef.exe")
if (Test-Path $ResolvedPdfium) {
    Copy-Item $ResolvedPdfium (Join-Path $FullDir "pdfium.dll")
} else {
    Write-Warning "pdfium.dll not found at $ResolvedPdfium; Portable Full will lack bundled pdfium.dll."
}
Copy-Item (Join-Path $Root "themes") (Join-Path $FullDir "themes") -Recurse
Copy-Item (Join-Path $Root "mods") (Join-Path $FullDir "mods") -Recurse
Copy-Item (Join-Path $Root "README.md") (Join-Path $FullDir "README.md")
Copy-Item (Join-Path $Root "LICENSE") (Join-Path $FullDir "LICENSE")
Copy-Item (Join-Path $Root "NOTICE") (Join-Path $FullDir "NOTICE")
Set-Content -Path (Join-Path $FullDir "PORTABLE_QUICKSTART.txt") -Value $PortableQuickstart -Encoding UTF8

$FullZip = Join-Path $ResolvedOut "$FullName.zip"
New-CleanZip $FullDir $FullZip
$CreatedZips += $FullZip

# 2. Standalone Lite Edition (Smallest single-EXE bundle without pdfium.dll)
$LiteName = "pede-ef-v$Version-windows-x64-standalone-lite"
$LiteDir = Join-Path $StageRoot $LiteName
New-Item -ItemType Directory -Force -Path (Join-Path $LiteDir "scripts") | Out-Null
Copy-Item $ResolvedExe (Join-Path $LiteDir "pede-ef.exe")
Copy-Item (Join-Path $Root "themes") (Join-Path $LiteDir "themes") -Recurse
Copy-Item (Join-Path $Root "scripts\fetch-pdfium.ps1") (Join-Path $LiteDir "scripts\fetch-pdfium.ps1")
Copy-Item (Join-Path $Root "README.md") (Join-Path $LiteDir "README.md")
Copy-Item (Join-Path $Root "LICENSE") (Join-Path $LiteDir "LICENSE")
Copy-Item (Join-Path $Root "NOTICE") (Join-Path $LiteDir "NOTICE")
Set-Content -Path (Join-Path $LiteDir "PORTABLE_QUICKSTART.txt") -Value $PortableQuickstart -Encoding UTF8

$LiteZip = Join-Path $ResolvedOut "$LiteName.zip"
New-CleanZip $LiteDir $LiteZip
$CreatedZips += $LiteZip

# 3. MCP Agent Pack (Turnkey headless AI agent / automation bundle)
$McpName = "pede-ef-v$Version-windows-x64-mcp-agent-pack"
$McpDir = Join-Path $StageRoot $McpName
New-Item -ItemType Directory -Force -Path $McpDir | Out-Null
Copy-Item $ResolvedExe (Join-Path $McpDir "pede-ef.exe")
if (Test-Path $ResolvedPdfium) {
    Copy-Item $ResolvedPdfium (Join-Path $McpDir "pdfium.dll")
}
$McpExample = @"
{
  "mcpServers": {
    "pede-ef": {
      "command": "C:\\Tools\\pede-ef\\pede-ef.exe",
      "args": ["--mcp"]
    }
  }
}
"@
Set-Content -Path (Join-Path $McpDir "mcp-config.example.json") -Value $McpExample -Encoding UTF8
Copy-Item (Join-Path $Root "docs\MCP_AGENT_GUIDE.md") (Join-Path $McpDir "MCP_AGENT_GUIDE.md")
Copy-Item (Join-Path $Root "README.md") (Join-Path $McpDir "README.md")
Copy-Item (Join-Path $Root "LICENSE") (Join-Path $McpDir "LICENSE")
Copy-Item (Join-Path $Root "NOTICE") (Join-Path $McpDir "NOTICE")

$McpZip = Join-Path $ResolvedOut "$McpName.zip"
New-CleanZip $McpDir $McpZip
$CreatedZips += $McpZip

# Generate SHA256SUMS.txt
$SumLines = foreach ($z in $CreatedZips) {
    $hash = (Get-FileHash -Path $z -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $(Split-Path -Leaf $z)"
}
$SumsPath = Join-Path $ResolvedOut "SHA256SUMS.txt"
Set-Content -Path $SumsPath -Value ($SumLines -join "`r`n") -Encoding UTF8

Remove-Item -Path $StageRoot -Recurse -Force -ErrorAction SilentlyContinue

Write-Host "Created portable release artifacts in ${ResolvedOut}:"
Get-ChildItem $ResolvedOut | Select-Object Name, Length
