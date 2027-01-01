<div align="center">
  <img src="assets/logo.png" width="120" height="120" alt="agy-rpc logo" />
  <h1>agy-rpc</h1>
  <p><strong>Ultra-lightweight Discord Rich Presence plugin &amp; sidecar for Google Antigravity 2</strong></p>
  <p>
    <code>v0.3.0</code> ·
    <code>~282 KiB binary</code> ·
    <code>~4.1 MB RAM</code> ·
    <code>0 external crates</code> ·
    <a href="LICENSE"><code>MITNC-1.1 (MIT + No Capture)</code></a>
  </p>
  <p>
    <a href="#preview">Preview</a> ·
    <a href="#quick-start">Quick Start</a> ·
    <a href="#configuration">Configuration</a> ·
    <a href="#privacy">Privacy</a> ·
    <a href="#troubleshooting">Troubleshooting</a> ·
    <a href="#license">License</a>
  </p>
</div>

Broadcast your live **Google Antigravity 2** session to **Discord** (or **Vesktop** via arRPC) using a single, zero-dependency Rust binary. Shows elapsed time, active workspace basename, formatted model label, and generic agent activity — without ever touching prompts, file paths, or command arguments.

> **Note:** Antigravity sidecars run only in the **Antigravity App (2.x)** from global plugins (`~/.gemini/config/plugins/`), not from workspace plugins or the IDE/CLI.

## Preview

<p align="center">
  <img src="assets/preview.png" alt="Discord Rich Presence preview showing Active Session and Idle State" width="100%" />
</p>

## Why `agy-rpc`?

Most Discord Rich Presence plugins embed a Node.js runtime or poll JSON files on disk every few seconds. `agy-rpc` is written in pure Rust `std` with zero external crates:

| Feature | Typical Node.js RPC Sidecar | `agy-rpc` (v0.3.0) |
| :--- | :--- | :--- |
| **Memory footprint** | ~45–65 MB RAM (Node + V8) | **~4.1 MB Working Set** (~0.64 MB Private RAM) |
| **Binary size** | Node runtime + `node_modules` | **~282 KiB** single native binary (`281.5 KiB` Win x64) |
| **Dependencies** | Dozens of npm packages | **0 external crates** (Rust `std` only) |
| **Hot-path transport** | Periodic disk polling | **Local IPC** (Named Pipe / Unix socket) + atomic fallback |
| **Idle disk I/O** | Continuous stat/read loops | **Zero** (OS watchers: `FindFirstChangeNotificationW`, `inotify`, `kqueue`) |
| **Install experience** | Requires Node.js / npm | **Prebuilt binaries** for Windows, macOS &amp; Linux (SHA-256 verified) |

## Quick Start

No Rust toolchain required — the install scripts automatically fetch a SHA-256 verified prebuilt binary from GitHub Releases on [h0tp-ftw/agy-rpc](https://github.com/h0tp-ftw/agy-rpc).

### 1. Create a Discord Application (~1 minute)

1. Open the [Discord Developer Portal](https://discord.com/developers/applications) and click **New Application**.
2. Name it **`Antigravity`** (this becomes the bold title line on your Discord profile) and copy the **Application ID** from **General Information**.
3. *(Optional, recommended)* Go to **Rich Presence → Art Assets**, click **Add Image(s)**, upload [`assets/discord-icon.png`](assets/discord-icon.png) (512×512 ready-to-upload tile), and name the asset **`antigravity`** (all lowercase).

### 2. Install the Plugin

Clone the repository and run the installer for your OS. It downloads the verified binary into `sidecars/discord_rpc/`, installs `agy-rpc` onto your user `PATH` for hooks, validates the manifest, and registers the plugin with Antigravity:

**Windows (PowerShell):**

```powershell
git clone https://github.com/h0tp-ftw/agy-rpc.git
cd agy-rpc
.\scripts\install.ps1 -Prebuilt
```

**macOS / Linux (Bash):**

```bash
git clone https://github.com/h0tp-ftw/agy-rpc.git
cd agy-rpc
./scripts/install.sh --prebuilt
```

*(Prefer building from source? Omit `-Prebuilt` / `--prebuilt` — if `cargo` is installed, the script compiles locally; otherwise it falls back to the prebuilt release automatically.)*

### 3. Enable &amp; Enter Your Application ID

1. Open **Antigravity 2 → Plugins → Installed**, find **Discord Rich Presence**, and click **⋮ → Enable**.
2. Antigravity will prompt you for the required **`DISCORD_CLIENT_ID`** — paste your **Application ID** and confirm.
3. *(If the plugin does not appear immediately in the Installed tab, refresh or restart Antigravity 2.)*

Your Discord profile will now show **Playing Antigravity** with elapsed time whenever Antigravity 2 is open, and live workspace / model / action updates while agents are running.

## Privacy

`agy-rpc` is privacy-first by design:

- **Never sent to Discord:** prompts, conversation titles, full file paths, filenames, shell commands, tool arguments, or URLs.
- **Only sent to Discord (all toggleable in `config.json`):** workspace folder basename (e.g., `agy-rpc`), formatted model label (e.g., `Gemini 3.6 Flash (Medium)`), and generic action categories (e.g., `Editing code`, `Running commands`, `Using browser agent`, `Calling MCP tools`).
- **Local-only transport:** `agy-rpc hook` streams stdin without allocating large `toolCall.args` payloads and communicates strictly over your local machine's Discord IPC pipe / Unix socket.

## Configuration

The sidecar and hook share a config &amp; state directory (changes to `config.json` reload live without restarting Antigravity):

| Platform | Config Path |
| :--- | :--- |
| **Windows** | `%APPDATA%\antigravity-discord-rpc\config.json` |
| **macOS** | `~/Library/Application Support/antigravity-discord-rpc/config.json` |
| **Linux** | `${XDG_STATE_HOME:-~/.local/state}/antigravity-discord-rpc/config.json` |

*(Override the directory at any time with the `AGY_RPC_STATE_DIR` environment variable.)*

### Example `config.json`

```json
{
  "largeImage": "antigravity",
  "largeText": "Google Antigravity 2",
  "smallImage": "",
  "smallText": "",
  "showWorkspace": true,
  "showModel": true,
  "showAction": true,
  "idleTimeoutSeconds": 300,
  "idleDetails": "In Antigravity App",
  "idleState": "Idle — ready for the next task",
  "activeDetailsTemplate": "Working in {workspace}",
  "activeDetailsNoWorkspace": "Agent is working",
  "buttons": [
    { "label": "Try Antigravity", "url": "https://antigravity.google" }
  ]
}
```

### Reference

| Key | Type | Default | Description |
| :--- | :--- | :--- | :--- |
| `clientId` | `string` | `""` | Optional Discord Application ID override (precedence: `--client-id` CLI flag > `config.json` > `DISCORD_CLIENT_ID` env). |
| `appLabel` | `string` | `"Google Antigravity 2"` | Fallback label used by the sidecar. |
| `largeImage` | `string` | `"antigravity"` | Discord Art Asset key (lowercase) or `https://` / `mp:` image URL. |
| `largeText` | `string` | `"Google Antigravity 2"` | Hover tooltip on the large presence image. |
| `smallImage` | `string` | `""` | Optional small badge asset key or `https://` / `mp:` image URL. |
| `smallText` | `string` | `""` | Hover tooltip on the small badge image. |
| `showWorkspace` | `boolean` | `true` | Show the active workspace folder basename. |
| `showModel` | `boolean` | `true` | Show the formatted model name (e.g., `Gemini 3.6 Flash (Medium)`). |
| `showAction` | `boolean` | `true` | Show generic tool action categories (e.g., `Editing code`). |
| `idleTimeoutSeconds` | `number` | `300` | Seconds of inactivity before switching to idle status (clamped to `15`–`86400`). |
| `idleDetails` | `string` | `"In Antigravity App"` | Top detail line shown when idle. |
| `idleState` | `string` | `"Idle — ready for the next task"` | Bottom state line shown when idle. |
| `activeDetailsTemplate` | `string` | `"Working in {workspace}"` | Detail line template when a workspace is active (`{workspace}` is replaced). |
| `activeDetailsNoWorkspace` | `string` | `"Agent is working"` | Detail line used when `showWorkspace` is `false` or no workspace is open. |
| `buttons` | `array` | `[]` | Up to 2 `{ "label", "url" }` buttons (`label` ≤ 32 chars, `http://` or `https://` `url` ≤ 512 chars). Discord does not open your own RPC buttons when clicked on your own profile — others can click them normally. |

## Troubleshooting

- **Nothing shows up on Discord / Vesktop:**
  - Verify `agy-rpc` is on your `PATH` (`agy-rpc --version`).
  - Confirm Discord desktop or Vesktop (with arRPC enabled, default on) is running and **Activity Privacy → Share your detected activities** is enabled in Discord settings.
  - Check that `DISCORD_CLIENT_ID` is your 15–22 digit numeric **Application ID** (not the Public Key or Client Secret).
  - On Linux with Flatpak/Snap Discord or Vesktop, verify the IPC socket is reachable under `$XDG_RUNTIME_DIR` or `/tmp`.
  - Inspect sidecar logs under `~/.gemini/antigravity/sidecar_data/<sidecarId>/logs/`.
- **Presence shows text but no icon:**
  - Upload [`assets/discord-icon.png`](assets/discord-icon.png) under **Discord Developer Portal → Rich Presence → Art Assets** with the exact lowercase key `antigravity`, or set `"largeImage"` in `config.json` to a direct `https://` image URL.
  - Newly uploaded Discord Art Assets can take a few minutes to propagate.

## Updating &amp; Uninstalling

- **Update:** Pull the latest changes (or target a specific tag with `-Version vX.Y.Z` / `--version vX.Y.Z`) and re-run `.\scripts\install.ps1 -Prebuilt` (Windows) or `./scripts/install.sh --prebuilt` (macOS/Linux).
- **Uninstall:** Disable and remove **Discord Rich Presence** under **Antigravity 2 → Plugins → Installed**, remove `agy-rpc` from your user `PATH`, and optionally delete your `antigravity-discord-rpc` config/state directory.

## Local Development &amp; Testing

```bash
# Run all unit + mock named-pipe / Unix socket IPC integration tests
cargo test --locked

# Check formatting and lints
cargo fmt --check
cargo clippy --all-targets -- -D warnings

# Build the size-optimized release binary (~282 KiB)
cargo build --release --locked

# Preview the Discord activity JSON payload without connecting
./target/release/agy-rpc sidecar --dry-run

# Test the live handshake + SET_ACTIVITY against a running Discord/Vesktop client
# (Discord clears presence when this short-lived test command exits)
./target/release/agy-rpc sidecar --once --client-id <YOUR_APPLICATION_ID>
```

## License

Licensed under the **[MIT + No Capture License (MITNC-1.1)](LICENSE)** (`SPDX-License-Identifier: LicenseRef-MITNC-1.1`, source-available) — MIT-style permissive terms excluding Controlled Groups that impose asymmetric AI research restrictions or VIP gating.

> **Disclaimer:** `agy-rpc` is an independent, unofficial community plugin and is not affiliated with, endorsed by, or sponsored by Google LLC or Discord Inc. Google Antigravity and Discord names and logos are trademarks of their respective owners.
