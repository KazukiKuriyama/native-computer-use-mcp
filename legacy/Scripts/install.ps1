$ErrorActionPreference = "Stop"

$Repo = "KazukiKuriyama/native-computer-use-mcp"
$Version = if ($env:NATIVE_COMPUTER_USE_VERSION) { $env:NATIVE_COMPUTER_USE_VERSION } else { "latest" }
$InstallDir = if ($env:NATIVE_COMPUTER_USE_DIR) { $env:NATIVE_COMPUTER_USE_DIR } else { Join-Path $env:LOCALAPPDATA "native-computer-use-mcp" }

if ($Version -eq "latest") {
    $Release = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/latest" -Headers @{ "User-Agent" = "native-computer-use-mcp-installer" }
    $Tag = $Release.tag_name
    if (-not $Tag) { throw "Could not resolve latest release tag from GitHub." }
} else {
    $Tag = $Version
}

$BaseUrl = "https://github.com/$Repo/releases/download/$Tag"
$Archive = "native-computer-use-mcp-$Tag.zip"
$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("ncu-mcp-" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $TmpDir | Out-Null

try {
    $ArchivePath = Join-Path $TmpDir $Archive
    $SumsPath = Join-Path $TmpDir "SHA256SUMS.txt"
    Write-Host "Downloading $Archive ($Tag)..."
    Invoke-WebRequest -Uri "$BaseUrl/$Archive" -OutFile $ArchivePath
    Invoke-WebRequest -Uri "$BaseUrl/SHA256SUMS.txt" -OutFile $SumsPath

    $Expected = $null
    foreach ($line in Get-Content $SumsPath) {
        if ($line -match '^([0-9a-fA-F]{64})\s+\*?(.+)$' -and $Matches[2].Trim() -eq $Archive) {
            $Expected = $Matches[1].ToLowerInvariant()
            break
        }
    }
    if (-not $Expected) { throw "Checksum entry not found for $Archive." }

    $Actual = (Get-FileHash -Path $ArchivePath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($Actual -ne $Expected) { throw "SHA256 checksum mismatch for $Archive." }

    $ExtractDir = Join-Path $TmpDir "extract"
    Expand-Archive -Path $ArchivePath -DestinationPath $ExtractDir -Force
    $SrcDir = (Get-ChildItem -Path $ExtractDir -Directory | Select-Object -First 1).FullName
    if (-not $SrcDir) { throw "Extracted archive did not contain a source directory." }

    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
    foreach ($item in Get-ChildItem -Path $SrcDir -Force) {
        $dest = Join-Path $InstallDir $item.Name
        if (Test-Path $dest) { Remove-Item -Path $dest -Recurse -Force }
        Copy-Item -Path $item.FullName -Destination $dest -Recurse -Force
    }

    Write-Host "Installed $Tag to $InstallDir"
    Push-Location $InstallDir
    try {
        if (Get-Command uv -ErrorAction SilentlyContinue) {
            & uv run --no-project --python 3.12 Scripts\setup.py @args
        } elseif (Get-Command py -ErrorAction SilentlyContinue) {
            & py -3.12 Scripts\setup.py @args
        } elseif (Get-Command python -ErrorAction SilentlyContinue) {
            & python Scripts\setup.py @args
        } else {
            throw "Install uv (https://docs.astral.sh/uv/) or Python 3.12+, then re-run this installer."
        }
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    } finally {
        Pop-Location
    }
} finally {
    if (Test-Path $TmpDir) { Remove-Item -Path $TmpDir -Recurse -Force }
}
