#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"

cargo install --path .
cargo build --release
cp target/release/agy-rpc sidecars/discord_rpc/agy-rpc
chmod +x sidecars/discord_rpc/agy-rpc
agy plugin validate --strict .
agy plugin install .
echo "Installed Discord Rich Presence plugin with bundled agy-rpc."
