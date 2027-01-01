# Discord Rich Presence for Google Antigravity 2

A **zero-dependency Rust** **Antigravity App (Antigravity 2) plugin** that broadcasts your live Antigravity status to Discord (or Vesktop via arRPC) using the local Discord IPC pipe.

- **Single ~250 KB native binary (`agy-rpc`)** — compiled from pure Rust `std` with zero external crates (`~3.9 MB` WorkingSet / `~0.6 MB` Private RAM, `< 5 ms` hook cold start).
- **Event-driven sidecar daemon (`agy-rpc sidecar`)** — uses native OS directory watchers (`FindFirstChangeNotificationW` + `WaitForMultipleObjects` on Windows, `inotify` + `eventfd` on Linux, `kqueue` on macOS) + exact idle-timeout scheduling for zero idle disk reads, reconnects automatically if Discord/Vesktop restarts, tracks session elapsed time, and clears your presence on exit.
- **Zero-disk-IO hot-path hooks (`hooks.json` + `agy-rpc hook`)** — sends `PreInvocation` and `PostToolUse` updates directly to the sidecar over a local named pipe / Unix socket with zero disk writes, streams stdin without allocating huge `toolCall.args` payloads, and falls back atomically to `state.json` when the sidecar isn't running.
- **Privacy-first by default** — never sends prompts, conversation titles, file paths, command arguments, or URLs to Discord. Only sends workspace basename, formatted model label, and generic action categories (e.g. `Editing code`, `Running commands`).

> **Note:** Antigravity sidecars run only in the **Antigravity App (2.x)** from global plugins (`~/.gemini/config/plugins/`), not from workspace plugins or the IDE/CLI.

## Prerequisites

- **Discord desktop** or **Vesktop** (with arRPC enabled — default on)
- **Rust toolchain** (`cargo` / `rustc`) — *optional*: the install scripts automatically download a SHA-256 verified prebuilt binary from GitHub Releases if `cargo` is not installed (or when `-Prebuilt` / `--prebuilt` is passed).
- A **Discord Application ID (Client ID)** — takes ~1 minute:
  1. Open <https://discord.com/developers/applications> and click **New Application**.
  2. Name it **`Antigravity`** (this becomes the bold title line on your Discord profile).
  3. Copy the **Application ID** from **General Information**.
  4. *(Optional)* Upload a 512×512 logo under **Rich Presence → Art Assets** with the key **`antigravity`** (all lowercase).

## Build, Install & Enable

1. Clone this repository and run the installer (bundles `agy-rpc` into `sidecars/discord_rpc/`, installs `agy-rpc` onto your user `PATH` for hooks, validates, and installs the plugin):

   **Windows (PowerShell):**
   ```powershell
   git clone https://github.com/h0tp-ftw/agy-rpc.git
   cd agy-rpc
   .\scripts\install.ps1            # builds from source (auto-downloads prebuilt if cargo is missing)
   .\scripts\install.ps1 -Prebuilt  # force SHA-256 verified GitHub Release binary
   ```

   **macOS / Linux:**
   ```bash
   git clone https://github.com/h0tp-ftw/agy-rpc.git
   cd agy-rpc
   ./scripts/install.sh             # builds from source (auto-downloads prebuilt if cargo is missing)
   ./scripts/install.sh --prebuilt  # force SHA-256 verified GitHub Release binary
   ```

2. Open **Antigravity 2 → Plugins → Installed**, find **Discord Rich Presence**, click **⋮ → Enable**.
3. Because the sidecar declares a required `DISCORD_CLIENT_ID` argument, Antigravity will prompt you with a **Set up** dialog — paste your **Application ID** and confirm.
4. *(If the plugin doesn't appear immediately in the Installed tab, refresh or restart Antigravity 2.)*

Your Discord profile will now show **Playing Antigravity** with elapsed time whenever Antigravity 2 is open, and live workspace / model / action updates while agents are working.

## Optional Configuration

The sidecar and hook share a small state & config folder:

- **Windows:** `%APPDATA%\antigravity-discord-rpc\`
- **macOS:** `~/Library/Application Support/antigravity-discord-rpc/`
- **Linux:** `${XDG_STATE_HOME:-~/.local/state}/antigravity-discord-rpc/`

Create `config.json` in that folder to customize behavior live (no restart needed):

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

- `largeImage` / `smallImage` accept either a lowercase Discord Developer Portal asset key or an `https://` image URL (or `mp:` proxy URL).
- `buttons` supports up to 2 entries (`label` ≤ 32 chars, `http://` or `https://` `url` ≤ 512 chars). Note: Discord does not open your own RPC buttons when you click them on your own profile — other users can click them normally.
- `clientId` in `config.json` also overrides the `DISCORD_CLIENT_ID` argument if you want to switch apps later.

## Local Testing & Development

```bash
# Run unit + mock named-pipe / Unix socket IPC integration tests
cargo test

# Build the size-optimized release binary (~250 KB)
cargo build --release

# Preview the Discord activity JSON payload without connecting
./target/release/agy-rpc sidecar --dry-run

# Validate the handshake and SET_ACTIVITY call against a running Discord/Vesktop client
# (Discord clears presence when this short-lived test command exits)
./target/release/agy-rpc sidecar --once --client-id <YOUR_APPLICATION_ID>
```

Sidecar logs are stored under `~/.gemini/antigravity/sidecar_data/<sidecarId>/logs/`.

## Troubleshooting

- **Nothing shows up on Discord/Vesktop:**
  - Verify `agy-rpc` is on your `PATH` (`agy-rpc --version`).
  - Verify Discord/Vesktop is running and **Activity Privacy → Share your detected activities** is enabled in Discord settings.
  - Check that your `DISCORD_CLIENT_ID` is a 15–22 digit numeric Application ID (not the Public Key or Client Secret).
  - On Linux with Flatpak/Snap Discord or Vesktop, make sure the IPC socket is reachable under `$XDG_RUNTIME_DIR` or `/tmp`.
- **Presence shows text but no icon:**
  - Upload a square image in your Discord Developer Portal app under **Rich Presence → Art Assets** named `antigravity`, or set `"largeImage"` in `config.json` to a direct `https://` image URL.
  - Newly uploaded Discord art assets can take a few minutes to propagate.

## License

[MIT](LICENSE)
