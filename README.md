<div align="center">
  <img src="assets/logo.png" width="120" height="120" alt="agy-rpc logo" />
  <h1>agy-rpc</h1>
  <p><strong>Ultra-lightweight Discord Rich Presence plugin &amp; sidecar for Google Antigravity 2</strong></p>
  <p>
    <code>v0.3.1</code> ·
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
  <img src="assets/preview.png" alt="Discord Rich Presence preview showing Active Session with Gemini 4 Neon (High) and Idle State" width="100%" />
</p>

## Why `agy-rpc`?

Most Discord Rich Presence plugins embed a heavy runtime or poll JSON files on disk every few seconds. `agy-rpc` runs a pure Rust `std` native binary with zero external crates:

| Feature | Typical Node.js RPC Sidecar | `agy-rpc` (v0.3.1) |
| :--- | :--- | :--- |
| **Memory footprint** | ~45–65 MB RAM (Node + V8) | **~4.1 MB Working Set** (~0.64 MB Private RAM) |
| **Binary size** | Node runtime + `node_modules` | **~282 KiB** single native binary (`281.5 KiB` Win x64) |
| **Dependencies** | Dozens of npm packages | **0 external crates** (Rust `std` only) |
| **Hot-path transport** | Periodic disk polling | **Local IPC** (Named Pipe / Unix socket) + atomic fallback |
| **Idle disk I/O** | Continuous stat/read loops | **Zero** (OS watchers: `FindFirstChangeNotificationW`, `inotify`, `kqueue`) |
| **Install experience** | Manual build + Discord app setup | **1-command install**, zero config, ready out of the box |

## Quick Start

Install directly into Antigravity with **one command** — no `git clone`, no Rust toolchain, and no Discord Developer Portal setup required:

```bash
agy plugin install https://github.com/h0tp-ftw/agy-rpc
```

That's it:
- Antigravity installs the plugin globally (`~/.gemini/config/plugins/discord-rpc/`) and syncs it automatically to the **Antigravity App**.
- On first launch, the plugin automatically downloads the **SHA-256 verified** ~282 KiB native binary for your OS from GitHub Releases and starts **enabled** immediately.
- Uses the pre-configured **Antigravity** Discord application (`1516436726841606345`) with the official full-color Antigravity icon out of the box.

*(If you already have Antigravity 2 open, restart it or toggle **Discord Rich Presence** under **Plugins → Installed** once to start broadcasting.)*

<details>
<summary><strong>Alternative: Build from source or run the standalone installer</strong></summary>

**Windows (PowerShell):**

```powershell
git clone https://github.com/h0tp-ftw/agy-rpc.git
cd agy-rpc
.\scripts\install.ps1            # builds locally if cargo is installed, otherwise downloads prebuilt
.\scripts\install.ps1 -Prebuilt  # force SHA-256 verified GitHub Release binary
```

**macOS / Linux (Bash):**

```bash
git clone https://github.com/h0tp-ftw/agy-rpc.git
cd agy-rpc
./scripts/install.sh             # builds locally if cargo is installed, otherwise downloads prebuilt
./scripts/install.sh --prebuilt  # force SHA-256 verified GitHub Release binary
```

</details>

## Privacy

`agy-rpc` is privacy-first by design:

- **Never sent to Discord:** prompts, conversation titles, full file paths, filenames, shell commands, tool arguments, or URLs.
- **Only sent to Discord (all toggleable in `config.json`):** workspace folder basename (e.g., `agy-rpc`), formatted model label (e.g., `Gemini 4 Neon (High)`), and generic action categories (e.g., `Editing code`, `Running commands`, `Using browser agent`, `Calling MCP tools`).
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
  "largeImage": "google-antigravity-icon-full-color",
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
| `clientId` | `string` | `"1516436726841606345"` | Discord Application ID (precedence: `--client-id` CLI flag > `config.json` > `DISCORD_CLIENT_ID` env > built-in default). |
| `appLabel` | `string` | `"Google Antigravity 2"` | Fallback label used by the sidecar. |
| `largeImage` | `string` | `"google-antigravity-icon-full-color"` | Discord Art Asset key (lowercase) or `https://` / `mp:` image URL. |
| `largeText` | `string` | `"Google Antigravity 2"` | Hover tooltip on the large presence image. |
| `smallImage` | `string` | `""` | Optional small badge asset key or `https://` / `mp:` image URL. |
| `smallText` | `string` | `""` | Hover tooltip on the small badge image. |
| `showWorkspace` | `boolean` | `true` | Show the active workspace folder basename. |
| `showModel` | `boolean` | `true` | Show the formatted model name (e.g., `Gemini 4 Neon (High)`). |
| `showAction` | `boolean` | `true` | Show generic tool action categories (e.g., `Editing code`). |
| `idleTimeoutSeconds` | `number` | `300` | Seconds of inactivity before switching to idle status (clamped to `15`–`86400`). |
| `idleDetails` | `string` | `"In Antigravity App"` | Top detail line shown when idle. |
| `idleState` | `string` | `"Idle — ready for the next task"` | Bottom state line shown when idle. |
| `activeDetailsTemplate` | `string` | `"Working in {workspace}"` | Detail line template when a workspace is active (`{workspace}` is replaced). |
| `activeDetailsNoWorkspace` | `string` | `"Agent is working"` | Detail line used when `showWorkspace` is `false` or no workspace is open. |
| `buttons` | `array` | `Try Antigravity` | Up to 2 `{ "label", "url" }` buttons (`label` ≤ 32 chars, `http://` or `https://` `url` ≤ 512 chars). Set to `[]` to hide. Discord does not open your own RPC buttons when clicked on your own profile — others can click them normally. |

<details>
<summary><strong>Optional: Use your own Discord Application ID</strong></summary>

1. Open the [Discord Developer Portal](https://discord.com/developers/applications) and click **New Application**.
2. Name it whatever you want Discord to show as the bold title line and copy its **Application ID**.
3. Under **Rich Presence → Art Assets**, upload [`assets/discord-icon.png`](assets/discord-icon.png) as `antigravity`.
4. Add `"clientId": "<YOUR_APPLICATION_ID>"` and `"largeImage": "antigravity"` to `config.json`.

</details>

## Troubleshooting

- **Nothing shows up on Discord / Vesktop:**
  - Confirm Discord desktop or Vesktop (with arRPC enabled, default on) is running and **Activity Privacy → Share your detected activities** is enabled in Discord settings.
  - On Linux with Flatpak/Snap Discord or Vesktop, verify the IPC socket is reachable under `$XDG_RUNTIME_DIR` or `/tmp`.
  - Inspect sidecar logs under `~/.gemini/antigravity/sidecar_data/<sidecarId>/logs/`.
- **Presence shows text but no icon:**
  - If you overrode `clientId` with your own Discord app, make sure `"largeImage"` in `config.json` matches an Art Asset uploaded to that app (or a direct `https://` image URL). Newly uploaded Discord Art Assets can take a few minutes to propagate.

## Updating &amp; Uninstalling

- **Update:** Run `agy plugin install https://github.com/h0tp-ftw/agy-rpc` again (or re-run `scripts/install.ps1 -Prebuilt` / `scripts/install.sh --prebuilt`).
- **Uninstall:** Run `agy plugin uninstall discord-rpc` (or remove **Discord Rich Presence** under **Antigravity 2 → Plugins → Installed**) and optionally delete your `antigravity-discord-rpc` config/state directory.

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
./target/release/agy-rpc sidecar --once
```

## License

Licensed under the **[MIT + No Capture License (MITNC-1.1)](LICENSE)** (`SPDX-License-Identifier: LicenseRef-MITNC-1.1`, source-available) — MIT-style permissive terms excluding Controlled Groups that impose asymmetric AI research restrictions or VIP gating.

> **Disclaimer:** `agy-rpc` is an independent, unofficial community plugin and is not affiliated with, endorsed by, or sponsored by Google LLC or Discord Inc. Google Antigravity and Discord names and logos are trademarks of their respective owners.
