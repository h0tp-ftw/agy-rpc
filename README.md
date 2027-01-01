<div align="center">

<img src="assets/logo.png" width="116" height="116" alt="agy-rpc logo" />

<h1>agy-rpc</h1>

<p>
  Discord Rich Presence for Google Antigravity 2 in a single 282 KiB native Rust binary.
</p>

<p>
  <img src="assets/badges.svg" alt="v0.3.1 · ~282 KiB binary · ~4.1 MB RAM · 0 external crates · Win, macOS, Linux · MITNC-1.1" />
</p>

<p>
  <a href="#quick-start">Quick start</a> &nbsp;·&nbsp;
  <a href="#preview">Preview</a> &nbsp;·&nbsp;
  <a href="#highlights">Highlights</a> &nbsp;·&nbsp;
  <a href="#benchmarks">Benchmarks</a> &nbsp;·&nbsp;
  <a href="#privacy">Privacy</a> &nbsp;·&nbsp;
  <a href="#configuration">Configuration</a> &nbsp;·&nbsp;
  <a href="#troubleshooting">Troubleshooting</a>
</p>

</div>

## Quick start

Install into Google Antigravity 2 with one command. You do not need `git`, Rust, or a Discord Developer Portal app:

```bash
agy plugin install https://github.com/h0tp-ftw/agy-rpc
```

When you run this:

1. Antigravity installs the plugin into `~/.gemini/config/plugins/discord-rpc/` and syncs it to the Antigravity App.
2. On first launch, the launcher downloads the SHA-256 verified `~282 KiB` binary for your OS from GitHub Releases and starts enabled.
3. The plugin uses the built-in Antigravity Discord application (`1516436726841606345`) with the full-color icon on both Discord and Vesktop (via arRPC).

> [!TIP]
> If Antigravity 2 is already open, restart it or toggle Discord Rich Presence under Plugins > Installed once to start broadcasting.

<details>
<summary>Alternative: standalone installer or build from source</summary>

<br />

Windows (PowerShell):

```powershell
git clone https://github.com/h0tp-ftw/agy-rpc.git
cd agy-rpc
.\scripts\install.ps1            # builds locally if cargo is installed, otherwise downloads prebuilt
.\scripts\install.ps1 -Prebuilt  # force SHA-256 verified GitHub Release binary
```

macOS / Linux (Bash):

```bash
git clone https://github.com/h0tp-ftw/agy-rpc.git
cd agy-rpc
./scripts/install.sh             # builds locally if cargo is installed, otherwise downloads prebuilt
./scripts/install.sh --prebuilt  # force SHA-256 verified GitHub Release binary
```

</details>

> [!NOTE]
> Antigravity sidecars run only in the Antigravity App (2.x) from global plugins (`~/.gemini/config/plugins/`), not from workspace plugins or the standalone IDE/CLI.

## Preview

<p align="center">
  <img src="assets/preview.png" alt="Discord Rich Presence preview showing Active Session with Editing code · Gemini 4 Neon (High) and Idle State" width="100%" />
</p>

## Highlights

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>Zero config</h3>
      Pre-wired with the Antigravity Discord application, full-color official artwork, and a <code>Try Antigravity</code> profile button.
    </td>
    <td width="50%" valign="top">
      <h3>Small Rust binary</h3>
      Compiled from Rust <code>std</code> with 0 external crates. The binary is <code>~282 KiB</code> and uses <code>~4.1 MB</code> Working Set RAM (<code>~0.64 MB</code> Private).
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>No idle disk polling</h3>
      Hooks send updates over local IPC (Named Pipe or Unix socket) with an atomic file fallback and native OS watchers (<code>FindFirstChangeNotificationW</code>, <code>inotify</code>, <code>kqueue</code>).
    </td>
    <td width="50%" valign="top">
      <h3>Local-only privacy</h3>
      Prompts, conversation titles, full file paths, filenames, shell commands, and tool arguments stay on your machine. Every displayed field can be turned off.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>Live config reload</h3>
      Edits to <code>config.json</code> apply right away without restarting Antigravity.
    </td>
    <td width="50%" valign="top">
      <h3>Cross-platform and Vesktop</h3>
      Prebuilt binaries ship for Windows x64, macOS (Apple Silicon and Intel), and Linux x64. Works with Discord desktop and Vesktop via arRPC.
    </td>
  </tr>
</table>

## Benchmarks

Most Discord Rich Presence plugins bundle Node.js or poll JSON files on disk every few seconds. `agy-rpc` compiles to a single native binary:

| Metric | Typical Node.js RPC sidecar | `agy-rpc` (`v0.3.1`) |
| :--- | :--- | :--- |
| Memory footprint | ~45 to 65 MB RAM (Node + V8) | ~4.1 MB Working Set (~0.64 MB Private) |
| Binary size | Node runtime + `node_modules` | ~282 KiB single binary (`281.5 KiB` Win x64) |
| Third-party dependencies | Dozens of npm packages | 0 external crates (Rust `std` only) |
| Hot-path transport | Periodic disk polling | Local IPC (Named Pipe / Unix socket) + atomic fallback |
| Idle disk I/O | Continuous stat/read loops | Zero (OS-native filesystem watchers) |
| Setup flow | Manual build + Discord Portal app | 1-command install, zero config |

<details>
<summary>How it works (architecture)</summary>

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

`agy-rpc` runs locally and sends nothing to external servers. `agy-rpc hook` streams stdin without buffering large `toolCall.args` payloads and writes only to your local Discord IPC socket.

| Never sent to Discord | Optionally sent (all toggleable) |
| :--- | :--- |
| Prompts and conversation titles | Workspace folder basename (e.g., `agy-rpc`) |
| Full file paths and filenames | Formatted model label (e.g., `Gemini 4 Neon (High)`) |
| Shell commands and tool arguments | Generic action category (e.g., `Editing code`, `Running commands`) |
| URLs, secrets, or clipboard data | Elapsed session timer and custom profile buttons |

## Configuration

Changes to `config.json` reload live without a restart. Set `AGY_RPC_STATE_DIR` to use a different directory.

| Platform | Config path |
| :--- | :--- |
| Windows | `%APPDATA%\antigravity-discord-rpc\config.json` |
| macOS | `~/Library/Application Support/antigravity-discord-rpc/config.json` |
| Linux | `${XDG_STATE_HOME:-~/.local/state}/antigravity-discord-rpc/config.json` |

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
<summary>Full <code>config.json</code> reference (15 keys)</summary>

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
| `idleTimeoutSeconds` | `number` | `300` | Seconds of inactivity before switching to idle status (clamped to `15` to `86400`). |
| `idleDetails` | `string` | `"In Antigravity App"` | Top detail line shown when idle. |
| `idleState` | `string` | `"Idle — ready for the next task"` | Bottom state line shown when idle. |
| `activeDetailsTemplate` | `string` | `"Working in {workspace}"` | Detail line template when a workspace is active (`{workspace}` is replaced). |
| `activeDetailsNoWorkspace` | `string` | `"Agent is working"` | Detail line used when `showWorkspace` is `false` or no workspace is open. |
| `buttons` | `array` | `Try Antigravity` | Up to 2 `{ "label", "url" }` buttons (`label` ≤ 32 chars, `http://` or `https://` `url` ≤ 512 chars). Set to `[]` to hide. Discord hides or ignores your own RPC buttons on your own profile; other users can see and click them. |

</details>

<details>
<summary>Optional: use your own Discord Application ID</summary>

<br />

1. Open the [Discord Developer Portal](https://discord.com/developers/applications) and click New Application.
2. Name it whatever you want Discord to show as the bold title line and copy its Application ID.
3. Under Rich Presence > Art Assets, upload [`assets/discord-icon.png`](assets/discord-icon.png) as `antigravity`.
4. Add `"clientId": "<YOUR_APPLICATION_ID>"` and `"largeImage": "antigravity"` to `config.json`.

</details>

## Troubleshooting

- Nothing shows up on Discord or Vesktop:
  - Confirm Discord desktop or Vesktop (with arRPC enabled, on by default) is running and Activity Privacy > Share your detected activities is turned on in Discord settings.
  - On Linux with Flatpak/Snap Discord or Vesktop, make sure the IPC socket is reachable under `$XDG_RUNTIME_DIR` or `/tmp`.
  - Check sidecar logs under `~/.gemini/antigravity/sidecar_data/<sidecarId>/logs/`.
- Presence shows text but no icon:
  - If you overrode `clientId` with your own Discord app, check that `"largeImage"` in `config.json` matches an Art Asset uploaded to that app (or a direct `https://` image URL). New Discord Art Assets can take a few minutes to propagate.

## Updating and uninstalling

```bash
# Update to the latest release
agy plugin install https://github.com/h0tp-ftw/agy-rpc

# Uninstall
agy plugin uninstall discord-rpc
```

You can also remove Discord Rich Presence under Antigravity 2 > Plugins > Installed and delete your `antigravity-discord-rpc` config directory.

<details>
<summary>Local development and testing</summary>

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

Licensed under the [MIT + No Capture License (MITNC-1.1)](LICENSE) (`SPDX-License-Identifier: LicenseRef-MITNC-1.1`, source-available), which applies MIT-style permissive terms while excluding Controlled Groups that impose asymmetric AI research restrictions or VIP gating.

<p align="center">
  <sub>
    <code>agy-rpc</code> is an independent, unofficial community plugin and is not affiliated with, endorsed by, or sponsored by Google LLC or Discord Inc.<br />
    Google Antigravity and Discord names and logos are trademarks of their respective owners.
  </sub>
</p>
