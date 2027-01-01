$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $repoRoot
try {
    cargo install --path .
    cargo build --release
    Copy-Item -Force 'target\release\agy-rpc.exe' 'sidecars\discord_rpc\agy-rpc.exe'
    agy plugin validate --strict .
    agy plugin install .
    Write-Host 'Installed Discord Rich Presence plugin with bundled agy-rpc.exe.'
} finally {
    Pop-Location
}
