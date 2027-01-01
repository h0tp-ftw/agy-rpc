[CmdletBinding()]
param(
    [switch]$Prebuilt,
    [string]$Version = 'latest',
    [string]$Repo = 'h0tp-ftw/agy-rpc'
)

$ErrorActionPreference = 'Stop'

if (-not $PSScriptRoot) {
    throw 'Run scripts/install.ps1 from a cloned repository rather than piping into Invoke-Expression.'
}

$RepoRoot = Split-Path -Parent $PSScriptRoot
$SidecarDir = Join-Path $RepoRoot 'sidecars\discord_rpc'
$SidecarBin = Join-Path $SidecarDir 'agy-rpc.exe'
$AssetName = 'agy-rpc-windows-x86_64.zip'

$HasCargo = $null -ne (Get-Command cargo -ErrorAction SilentlyContinue)
$InstallDir = if ($HasCargo) {
    if ($env:CARGO_HOME) { Join-Path $env:CARGO_HOME 'bin' } else { Join-Path $env:USERPROFILE '.cargo\bin' }
} else {
    Join-Path $env:LOCALAPPDATA 'Programs\agy-rpc\bin'
}
$PathBin = Join-Path $InstallDir 'agy-rpc.exe'
$UsePrebuilt = $Prebuilt -or (-not $HasCargo)

function Install-Binary([string]$Source, [string]$Dest) {
    $DestDir = Split-Path -Parent $Dest
    New-Item -ItemType Directory -Force -Path $DestDir | Out-Null
    if (Test-Path $Dest) {
        $Backup = "$Dest.old"
        Remove-Item -Path $Backup -Force -ErrorAction SilentlyContinue
        Move-Item -Path $Dest -Destination $Backup -Force
        Copy-Item -Path $Source -Destination $Dest -Force
        Remove-Item -Path $Backup -Force -ErrorAction SilentlyContinue
    } else {
        Copy-Item -Path $Source -Destination $Dest -Force
    }
}

$TempDir = $null
try {
    if ($UsePrebuilt) {
        if ($PSVersionTable.PSEdition -ne 'Core') {
            [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
        }
        $ProgressPreference = 'SilentlyContinue'

        if (-not $Prebuilt) {
            Write-Host "cargo not found; downloading prebuilt release ($Version) from $Repo..."
        } else {
            Write-Host "Downloading prebuilt release ($Version) from $Repo..."
        }

        $BaseUrl = if ($Version -eq 'latest') {
            "https://github.com/$Repo/releases/latest/download"
        } else {
            "https://github.com/$Repo/releases/download/$Version"
        }

        $TempDir = Join-Path ([System.IO.Path]::GetTempPath()) ("agy-rpc-" + [System.Guid]::NewGuid().ToString('N'))
        New-Item -ItemType Directory -Force -Path $TempDir | Out-Null

        $ArchivePath = Join-Path $TempDir $AssetName
        $SumsPath = Join-Path $TempDir 'SHA256SUMS.txt'

        Invoke-WebRequest -Uri "$BaseUrl/$AssetName" -OutFile $ArchivePath -UseBasicParsing
        Invoke-WebRequest -Uri "$BaseUrl/SHA256SUMS.txt" -OutFile $SumsPath -UseBasicParsing

        $ExpectedLine = Get-Content $SumsPath | Where-Object { $_ -match "\s+\*?$([regex]::Escape($AssetName))$" } | Select-Object -First 1
        if (-not $ExpectedLine) {
            throw "Could not find SHA256 checksum for $AssetName in SHA256SUMS.txt"
        }

        $ExpectedHash = ($ExpectedLine -split '\s+')[0].ToLowerInvariant()
        if ($ExpectedHash -notmatch '^[0-9a-f]{64}$') {
            throw "Invalid SHA256 digest format in SHA256SUMS.txt: $ExpectedHash"
        }
        $ActualHash = (Get-FileHash -Path $ArchivePath -Algorithm SHA256).Hash.ToLowerInvariant()

        if ($ActualHash -ne $ExpectedHash) {
            throw "SHA256 mismatch for $AssetName!`nExpected: $ExpectedHash`nActual:   $ActualHash"
        }
        Write-Host "SHA256 verified: $ActualHash"

        $ExtractDir = Join-Path $TempDir 'extract'
        Expand-Archive -Path $ArchivePath -DestinationPath $ExtractDir -Force
        $SourceBin = Join-Path $ExtractDir 'agy-rpc.exe'
        if (-not (Test-Path $SourceBin)) {
            throw "Archive did not contain agy-rpc.exe"
        }
    } else {
        Write-Host "Building agy-rpc from source..."
        Push-Location $RepoRoot
        try {
            cargo build --release --locked
            if ($LASTEXITCODE -ne 0) {
                throw "cargo build --release failed with exit code $LASTEXITCODE"
            }
        } finally {
            Pop-Location
        }
        $SourceBin = Join-Path $RepoRoot 'target\release\agy-rpc.exe'
    }

    Install-Binary -Source $SourceBin -Dest $SidecarBin
    Write-Host "Installed sidecar binary -> $SidecarBin"

    Install-Binary -Source $SourceBin -Dest $PathBin
    Write-Host "Installed PATH binary    -> $PathBin"

    $PathEntries = ($env:PATH -split ';') | ForEach-Object { $_.Trim('"').TrimEnd('\') }
    if ($PathEntries -notcontains $InstallDir.TrimEnd('\')) {
        Write-Warning "$InstallDir is not currently on your PATH. Add it so hooks.json can invoke 'agy-rpc'."
    }
} finally {
    if ($TempDir -and (Test-Path $TempDir)) {
        Remove-Item -Path $TempDir -Recurse -Force
    }
}

if (Get-Command agy -ErrorAction SilentlyContinue) {
    Push-Location $RepoRoot
    try {
        Write-Host "Validating plugin..."
        agy plugin validate --strict .
        if ($LASTEXITCODE -ne 0) {
            throw "agy plugin validate failed with exit code $LASTEXITCODE"
        }

        Write-Host "Installing plugin..."
        agy plugin install .
        if ($LASTEXITCODE -ne 0) {
            throw "agy plugin install failed with exit code $LASTEXITCODE"
        }
    } finally {
        Pop-Location
    }
} else {
    Write-Warning "'agy' CLI not found on PATH; skipping plugin validate/install."
}
