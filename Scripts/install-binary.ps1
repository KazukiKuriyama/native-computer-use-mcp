$ErrorActionPreference = "Stop"

$Repo = "KazukiKuriyama/native-computer-use-mcp"
$Version = if ($env:NATIVE_COMPUTER_USE_VERSION) { $env:NATIVE_COMPUTER_USE_VERSION } else { "latest" }
$InstallDir = if ($env:NATIVE_COMPUTER_USE_DIR) { $env:NATIVE_COMPUTER_USE_DIR } else { Join-Path $env:LOCALAPPDATA "native-computer-use-mcp" }
$Asset = "native-computer-use-mcp-x86_64-pc-windows-msvc.exe"

if ($Version -eq "latest") {
    $Release = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/latest" -Headers @{ "User-Agent" = "native-computer-use-mcp-installer" }
    $Tag = $Release.tag_name
    if (-not $Tag) { throw "Could not resolve latest release tag from GitHub." }
} else {
    $Tag = $Version
}

$BaseUrl = "https://github.com/$Repo/releases/download/$Tag"
$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("ncu-bin-" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $TmpDir | Out-Null

try {
    $BinTmp = Join-Path $TmpDir $Asset
    $SumsPath = Join-Path $TmpDir "SHA256SUMS-rust.txt"
    Write-Host "Downloading $Asset ($Tag)..."
    Invoke-WebRequest -Uri "$BaseUrl/$Asset" -OutFile $BinTmp
    Invoke-WebRequest -Uri "$BaseUrl/SHA256SUMS-rust.txt" -OutFile $SumsPath

    $Expected = $null
    foreach ($line in Get-Content $SumsPath) {
        if ($line -match '^([0-9a-fA-F]{64})\s+\*?(.+)$' -and $Matches[2].Trim() -eq $Asset) {
            $Expected = $Matches[1].ToLowerInvariant()
            break
        }
    }
    if (-not $Expected) { throw "Checksum entry not found for $Asset." }

    $Actual = (Get-FileHash -Path $BinTmp -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($Actual -ne $Expected) { throw "SHA256 checksum mismatch for $Asset." }

    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
    $Dest = Join-Path $InstallDir "native-computer-use-mcp.exe"
    Move-Item -Path $BinTmp -Destination $Dest -Force

    Write-Host "Installed $Tag (single binary, no Python/Node required) to $Dest"
    $Config = @{
        mcpServers = @{
            "desktop-control" = @{
                command = $Dest
                args = @()
            }
        }
    } | ConvertTo-Json -Depth 4
    Write-Host ""
    Write-Host "Add this to your MCP client config (add `"--background-only`" to args to hide foreground tools):"
    Write-Host $Config
} finally {
    if (Test-Path $TmpDir) { Remove-Item -Path $TmpDir -Recurse -Force }
}
