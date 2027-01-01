<div align="center">

<img src="assets/logo.png" width="116" height="116" alt="agy-rpc logo" />

<h1>agy-rpc</h1>

<p>
  <strong>Ultra-lightweight Discord Rich Presence for Google Antigravity 2.</strong><br />
  One command to install. Zero config. Single 282 KiB native Rust binary.
</p>

<p>
  <img src="assets/badges.svg" alt="v0.3.1 · ~282 KiB binary · ~4.1 MB RAM · 0 external crates · Win, macOS, Linux · MITNC-1.1" />
</p>

<p>
  <a href="#quick-start"><strong>Quick Start</strong></a> &nbsp;·&nbsp;
  <a href="#preview">Preview</a> &nbsp;·&nbsp;
  <a href="#highlights">Highlights</a> &nbsp;·&nbsp;
  <a href="#benchmarks">Benchmarks</a> &nbsp;·&nbsp;
  <a href="#privacy">Privacy</a> &nbsp;·&nbsp;
  <a href="#configuration">Configuration</a> &nbsp;·&nbsp;
  <a href="#troubleshooting">Troubleshooting</a>
</p>

</div>

## Quick Start

Install directly into **Google Antigravity 2** in one line — no `git clone`, no Rust toolchain, and no Discord Developer Portal setup:

```bash
agy plugin install https://github.com/h0tp-ftw/agy-rpc
```

That's it. Here is what happens automatically:

1. **Global install &amp; sync** — Antigravity installs the plugin into `~/.gemini/config/plugins/discord-rpc/` and syncs it to the **Antigravity App**.
2. **Verified auto-bootstrap** — On first launch, the launcher fetches the **SHA-256 verified** `~282 KiB` native binary for your OS from GitHub Releases and starts **enabled** immediately.
3. **Ready out of the box** — Uses the built-in **Antigravity** Discord application (`1516436726841606345`) with the official full-color icon on both **Discord** and **Vesktop** (via arRPC).

> [!TIP]
> If Antigravity 2 is already open, restart it or toggle **Discord Rich Presence** under **Plugins → Installed** once to start broadcasting.

<details>
<summary><strong>Alternative: Standalone installer or build from source</strong></summary>

<br />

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

> [!NOTE]
> Antigravity sidecars run only in the **Antigravity App (2.x)** from global plugins (`~/.gemini/config/plugins/`), not from workspace plugins or the standalone IDE/CLI.

## Preview

<p align="center">
  <img src="assets/preview.png" alt="Discord Rich Presence preview showing Active Session with Editing code · Gemini 4 Neon (High) and Idle State" width="100%" />
</p>

## Highlights

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>Zero-Config Out of the Box</h3>
      Pre-wired with the <strong>Antigravity</strong> Discord application, full-color official artwork, and a <code>Try Antigravity</code> profile button. Install once and forget it.
    </td>
    <td width="50%" valign="top">
      <h3>Featherweight Pure Rust</h3>
      Compiled from pure Rust <code>std</code> with <strong>0 external crates</strong>. Ships as a <code>~282 KiB</code> native binary using <code>~4.1 MB</code> Working Set RAM (<code>~0.64 MB</code> Private).
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>Zero Idle Disk I/O</h3>
      Hooks stream over local IPC (Named Pipe / Unix socket) with atomic file fallback and native OS watchers (<code>FindFirstChangeNotificationW</code>, <code>inotify</code>, <code>kqueue</code>) — no polling loops.
    </td>
    <td width="50%" valign="top">
      <h3>Privacy by Design</h3>
      Prompts, conversation titles, full file paths, filenames, shell commands, and tool arguments never leave your machine. Every visible field is toggleable.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>Live Config Reload</h3>
      Edit <code>config.json</code> to customize templates, idle timeouts, badges, or buttons — changes apply live without restarting Antigravity.
    </td>
    <td width="50%" valign="top">
      <h3>Cross-Platform + Vesktop</h3>
      Prebuilt binaries for Windows x64, macOS (Apple Silicon &amp; Intel), and Linux x64. Works seamlessly with official Discord desktop and Vesktop via arRPC.
    </td>
  </tr>
</table>

## Benchmarks

Most Discord Rich Presence plugins embed a heavy runtime or poll JSON files on disk every few seconds. `agy-rpc` is built like a system utility:

| Metric | Typical Node.js RPC Sidecar | `agy-rpc` (`v0.3.1`) |
| :--- | :--- | :--- |
| **Memory footprint** | ~45–65 MB RAM (Node + V8) | **~4.1 MB Working Set** (~0.64 MB Private) |
| **Binary size** | Node runtime + `node_modules` | **~282 KiB** single native binary (`281.5 KiB` Win x64) |
| **Third-party dependencies** | Dozens of npm packages | **0 external crates** (Rust `std` only) |
| **Hot-path transport** | Periodic disk polling | **Local IPC** (Named Pipe / Unix socket) + atomic fallback |
| **Idle disk I/O** | Continuous stat/read loops | **Zero** (OS-native filesystem watchers) |
| **Setup flow** | Manual build + Discord Portal app | **1-command install**, zero config |

<details>
<summary><strong>How it works (Architecture)</strong></summary>

<br />

```mermaid
flowchart LR
  A["Google Antigravity 2"] -->|"hooks & sidecar"| B["launcher.mjs<br/>(SHA-256 verified auto-fetch)"]
  B -->|"hook stdin stream"| C["agy-rpc hook<br/>(zero large-arg alloc)"]
  C -->|"Named Pipe / Unix Socket"| D["agy-rpc sidecar<br/>(OS watcher, 0 idle I/O)"]
  D -->|"Local Discord IPC"| E["Discord / Vesktop<br/>(Rich Presence)"]
```

</details>

## Privacy

`agy-rpc` is strictly local-only and never phones home. `agy-rpc hook` streams stdin without allocating large `toolCall.args` payloads and talks exclusively to your local Discord IPC socket.

| Never Sent to Discord | Optionally Sent (All Toggleable) |
| :--- | :--- |
| Prompts &amp; conversation titles | Workspace folder basename (e.g., `agy-rpc`) |
| Full file paths &amp; filenames | Formatted model label (e.g., `Gemini 4 Neon (High)`) |
| Shell commands &amp; tool arguments | Generic action category (e.g., `Editing code`, `Running commands`) |
| URLs, secrets, or clipboard data | Elapsed session timer &amp; custom profile buttons |

## Configuration

Changes to `config.json` reload live — no restart needed. Override the directory anytime with `AGY_RPC_STATE_DIR`.

| Platform | Config Path |
| :--- | :--- |
| **Windows** | `%APPDATA%\antigravity-discord-rpc\config.json` |
| **macOS** | `~/Library/Application Support/antigravity-discord-rpc/config.json` |
| **Linux** | `${XDG_STATE_HOME:-~/.local/state}/antigravity-discord-rpc/config.json` |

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

<details>
<summary><strong>Full <code>config.json</code> reference (15 keys)</strong></summary>

<br />

| Key | Type | Default | Description |
| :--- | :--- | :--- | :--- |
| `clientId` | `string` | `"1516436726841606345"` | Discord Application ID (precedence: `--client-id` flag > `config.json` > `DISCORD_CLIENT_ID` env > built-in default). |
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

</details>

<details>
<summary><strong>Optional: Use your own Discord Application ID</strong></summary>

<br />

1. Open the [Discord Developer Portal](https://discord.com/developers/applications) and click **New Application**.
2. Name it whatever you want Discord to display as the bold title line and copy its **Application ID**.
3. Under **Rich Presence → Art Assets**, upload [`assets/discord-icon.png`](assets/discord-icon.png) as `antigravity`.
4. Add `"clientId": "<YOUR_APPLICATION_ID>"` and `"largeImage": "antigravity"` to `config.json`.

</details>

## Troubleshooting

- **Nothing shows up on Discord / Vesktop**
  - Confirm Discord desktop or Vesktop (with arRPC enabled, default on) is running and **Activity Privacy → Share your detected activities** is turned on in Discord settings.
  - On Linux with Flatpak/Snap Discord or Vesktop, make sure the IPC socket is reachable under `$XDG_RUNTIME_DIR` or `/tmp`.
  - Check sidecar logs under `~/.gemini/antigravity/sidecar_data/<sidecarId>/logs/`.
- **Presence shows text but no icon**
  - If you overrode `clientId` with your own Discord app, ensure `"largeImage"` in `config.json` matches an Art Asset uploaded to that app (or a direct `https://` image URL). Newly uploaded Discord Art Assets can take a few minutes to propagate.

## Updating &amp; Uninstalling

```bash
# Update to the latest release
agy plugin install https://github.com/h0tp-ftw/agy-rpc

# Uninstall
agy plugin uninstall discord-rpc
```

*(You can also remove **Discord Rich Presence** under **Antigravity 2 → Plugins → Installed** and optionally delete your `antigravity-discord-rpc` config/state directory.)*

<details>
<summary><strong>Local Development &amp; Testing</strong></summary>

<br />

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

</details>

## License

Licensed under the **[MIT + No Capture License (MITNC-1.1)](LICENSE)** (`SPDX-License-Identifier: LicenseRef-MITNC-1.1`, source-available) — MIT-style permissive terms excluding Controlled Groups that impose asymmetric AI research restrictions or VIP gating.

<p align="center">
  <sub>
    <code>agy-rpc</code> is an independent, unofficial community plugin and is not affiliated with, endorsed by, or sponsored by Google LLC or Discord Inc.<br />
    Google Antigravity and Discord names and logos are trademarks of their respective owners.
  </sub>
</p>
