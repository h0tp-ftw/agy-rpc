#!/usr/bin/env bash
set -euo pipefail

if [[ -z "${BASH_SOURCE[0]:-}" ]]; then
  echo "Run scripts/install.sh from a cloned repository rather than piping into bash." >&2
  exit 1
fi

REPO="h0tp-ftw/agy-rpc"
VERSION="latest"
PREBUILT=0

usage() {
  cat <<'EOF'
Usage: ./scripts/install.sh [options]

Options:
  --prebuilt          Download prebuilt binary from GitHub Releases instead of building
  --version <tag>     Release tag to download (default: latest)
  --repo <owner/repo> GitHub repository (default: h0tp-ftw/agy-rpc)
  -h, --help          Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --prebuilt)
      PREBUILT=1
      shift
      ;;
    --version)
      VERSION="${2:?--version requires a value}"
      shift 2
      ;;
    --repo)
      REPO="${2:?--repo requires a value}"
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      usage >&2
      exit 1
      ;;
  esac
done

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd -- "$SCRIPT_DIR/.." && pwd)"
SIDECAR_DIR="$REPO_ROOT/sidecars/discord_rpc"
SIDECAR_BIN="$SIDECAR_DIR/agy-rpc"

if command -v cargo >/dev/null 2>&1; then
  HAS_CARGO=1
  INSTALL_DIR="${CARGO_HOME:-$HOME/.cargo}/bin"
else
  HAS_CARGO=0
  INSTALL_DIR="$HOME/.local/bin"
fi
PATH_BIN="$INSTALL_DIR/agy-rpc"

if [[ "$PREBUILT" -eq 1 || "$HAS_CARGO" -eq 0 ]]; then
  USE_PREBUILT=1
else
  USE_PREBUILT=0
fi

detect_asset() {
  local os arch
  os="$(uname -s)"
  arch="$(uname -m)"

  case "$os:$arch" in
    Linux:x86_64)
      echo "agy-rpc-linux-x86_64.tar.gz"
      ;;
    Darwin:x86_64)
      echo "agy-rpc-macos-x86_64.tar.gz"
      ;;
    Darwin:arm64|Darwin:aarch64)
      echo "agy-rpc-macos-aarch64.tar.gz"
      ;;
    *)
      echo "Unsupported platform for prebuilt binary: $os/$arch (install Rust and build from source)." >&2
      exit 1
      ;;
  esac
}

verify_sha256() {
  local sums_file="$1"
  local asset_name="$2"
  local line
  line="$(awk -v f="$asset_name" '{ name=$2; sub(/^\*/, "", name); if (name == f) { print; exit } }' "$sums_file")"
  if [[ -z "$line" ]]; then
    echo "Could not find SHA256 checksum for $asset_name in SHA256SUMS.txt" >&2
    exit 1
  fi

  if command -v sha256sum >/dev/null 2>&1; then
    printf '%s\n' "$line" | sha256sum -c -
  elif command -v shasum >/dev/null 2>&1; then
    printf '%s\n' "$line" | shasum -a 256 -c -
  else
    echo "Neither sha256sum nor shasum is available to verify $asset_name." >&2
    exit 1
  fi
}

TMP_DIR=""
cleanup() {
  if [[ -n "$TMP_DIR" && -d "$TMP_DIR" ]]; then
    rm -rf "$TMP_DIR"
  fi
}
trap cleanup EXIT

if [[ "$USE_PREBUILT" -eq 1 ]]; then
  command -v curl >/dev/null 2>&1 || {
    echo "curl is required for --prebuilt downloads." >&2
    exit 1
  }

  ASSET="$(detect_asset)"
  if [[ "$VERSION" == "latest" ]]; then
    BASE_URL="https://github.com/$REPO/releases/latest/download"
  else
    BASE_URL="https://github.com/$REPO/releases/download/$VERSION"
  fi

  if [[ "$PREBUILT" -eq 0 ]]; then
    echo "cargo not found; downloading prebuilt release ($VERSION) from $REPO..."
  else
    echo "Downloading prebuilt release ($VERSION) from $REPO..."
  fi

  TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/agy-rpc.XXXXXX")"
  curl -fsSL "$BASE_URL/$ASSET" -o "$TMP_DIR/$ASSET"
  curl -fsSL "$BASE_URL/SHA256SUMS.txt" -o "$TMP_DIR/SHA256SUMS.txt"

  (cd "$TMP_DIR" && verify_sha256 "SHA256SUMS.txt" "$ASSET")

  tar -xzf "$TMP_DIR/$ASSET" -C "$TMP_DIR"
  SOURCE_BIN="$TMP_DIR/agy-rpc"
  if [[ ! -f "$SOURCE_BIN" ]]; then
    echo "Archive did not contain agy-rpc" >&2
    exit 1
  fi
else
  echo "Building agy-rpc from source..."
  (cd "$REPO_ROOT" && cargo build --release --locked)
  SOURCE_BIN="$REPO_ROOT/target/release/agy-rpc"
fi

mkdir -p "$SIDECAR_DIR" "$INSTALL_DIR"
install -m 0755 "$SOURCE_BIN" "$SIDECAR_BIN"
install -m 0755 "$SOURCE_BIN" "$PATH_BIN"
echo "Installed sidecar binary -> $SIDECAR_BIN"
echo "Installed PATH binary    -> $PATH_BIN"

case ":$PATH:" in
  *":$INSTALL_DIR:"*) ;;
  *)
    echo "Warning: $INSTALL_DIR is not currently on your PATH. Add it so hooks.json can invoke 'agy-rpc'." >&2
    ;;
esac

if command -v agy >/dev/null 2>&1; then
  cd "$REPO_ROOT"
  echo "Validating plugin..."
  agy plugin validate --strict .
  echo "Installing plugin..."
  agy plugin install .
else
  echo "Warning: 'agy' CLI not found on PATH; skipping plugin validate/install." >&2
fi
