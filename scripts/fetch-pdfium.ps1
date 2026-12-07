$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$VendorDir = Join-Path $Root "vendor\pdfium"
$DllPath = Join-Path $VendorDir "pdfium.dll"

if (Test-Path $DllPath) {
    $len = (Get-Item $DllPath).Length
    if ($len -gt 5MB) {
        Write-Host "pdfium.dll already present ($len bytes) at $DllPath"
        exit 0
    }
}

New-Item -ItemType Directory -Force -Path $VendorDir | Out-Null
$TmpDir = Join-Path $env:TEMP ("pdfium-fetch-" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $TmpDir | Out-Null

try {
    $Archive = Join-Path $TmpDir "pdfium-win-x64.tgz"
    $Url = "https://github.com/bblanchon/pdfium-binaries/releases/latest/download/pdfium-win-x64.tgz"
    Write-Host "Downloading PDFium from $Url ..."
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    Invoke-WebRequest -Uri $Url -OutFile $Archive -UseBasicParsing

    Write-Host "Extracting pdfium.dll ..."
    & tar.exe -xzf $Archive -C $TmpDir
    if ($LASTEXITCODE -ne 0) {
        throw "tar extraction failed with exit code $LASTEXITCODE"
    }

    $ExtractedDll = Join-Path $TmpDir "bin\pdfium.dll"
    if (-not (Test-Path $ExtractedDll)) {
        $Found = Get-ChildItem -Path $TmpDir -Filter "pdfium.dll" -Recurse | Select-Object -First 1
        if (-not $Found) {
            throw "pdfium.dll not found in extracted archive"
        }
        $ExtractedDll = $Found.FullName
    }

    Copy-Item -Path $ExtractedDll -Destination $DllPath -Force
    $Size = (Get-Item $DllPath).Length
    Write-Host "Installed pdfium.dll ($Size bytes) to $DllPath"
} finally {
    if (Test-Path $TmpDir) {
        Remove-Item -Path $TmpDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}
