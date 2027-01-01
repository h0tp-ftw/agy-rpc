#!/usr/bin/env node
/**
 * Zero-dependency cross-platform bootstrapper for agy-rpc.
 *
 * Enables 1-command installation via:
 *   agy plugin install https://github.com/h0tp-ftw/agy-rpc
 *
 * Behavior:
 *  1. Prefers a local native binary in this folder (sidecars/discord_rpc/agy-rpc[.exe]).
 *  2. Otherwise uses the cached SHA-256 verified binary in the user's state dir.
 *  3. In `sidecar` mode, if no binary is present yet, downloads the matching release
 *     archive + SHA256SUMS.txt from GitHub Releases, verifies SHA-256, extracts, and
 *     caches it for future runs.
 *  4. In `hook` mode, never blocks on network (exits 0 if not yet cached) and forwards
 *     stdin/stdout directly to the native binary once available.
 */

import crypto from "node:crypto";
import fs from "node:fs";
import https from "node:https";
import os from "node:os";
import path from "node:path";
import { spawn, spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const REPO = process.env.AGY_RPC_REPO || "h0tp-ftw/agy-rpc";
const __dirname = path.dirname(fileURLToPath(import.meta.url));
const PLUGIN_ROOT = path.resolve(__dirname, "..", "..");
const IS_WIN = process.platform === "win32";
const BIN_NAME = IS_WIN ? "agy-rpc.exe" : "agy-rpc";

function getPluginVersion() {
  try {
    const manifest = JSON.parse(
      fs.readFileSync(path.join(PLUGIN_ROOT, "plugin.json"), "utf8"),
    );
    if (typeof manifest.version === "string" && manifest.version.trim()) {
      return manifest.version.trim();
    }
  } catch {
    // Fallback to latest release tag.
  }
  return "latest";
}

function getStateDir() {
  const override = process.env.AGY_RPC_STATE_DIR?.trim();
  if (override) return override;
  if (IS_WIN) {
    const appdata = process.env.APPDATA?.trim();
    if (appdata) return path.join(appdata, "antigravity-discord-rpc");
    return path.join(os.homedir(), "AppData", "Roaming", "antigravity-discord-rpc");
  }
  if (process.platform === "darwin") {
    return path.join(
      os.homedir(),
      "Library",
      "Application Support",
      "antigravity-discord-rpc",
    );
  }
  const xdg = process.env.XDG_STATE_HOME?.trim();
  if (xdg) return path.join(xdg, "antigravity-discord-rpc");
  return path.join(os.homedir(), ".local", "state", "antigravity-discord-rpc");
}

function getAssetName() {
  const p = process.platform;
  const a = process.arch;
  if (p === "win32" && a === "x64") return "agy-rpc-windows-x86_64.zip";
  if (p === "linux" && a === "x64") return "agy-rpc-linux-x86_64.tar.gz";
  if (p === "darwin" && a === "arm64") return "agy-rpc-macos-aarch64.tar.gz";
  if (p === "darwin" && a === "x64") return "agy-rpc-macos-x86_64.tar.gz";
  throw new Error(`Unsupported platform/arch for prebuilt agy-rpc: ${p}/${a}`);
}

function findExistingBinary(cachedPath) {
  const localPath = path.join(__dirname, BIN_NAME);
  if (fs.existsSync(localPath)) return localPath;
  if (fs.existsSync(cachedPath)) return cachedPath;
  return null;
}

function fetchBuffer(url, redirects = 5) {
  return new Promise((resolve, reject) => {
    const req = https.get(
      url,
      { headers: { "User-Agent": "agy-rpc-launcher" } },
      (res) => {
        if (
          res.statusCode &&
          res.statusCode >= 300 &&
          res.statusCode < 400 &&
          res.headers.location
        ) {
          res.resume();
          if (redirects <= 0) {
            reject(new Error(`Too many redirects fetching ${url}`));
            return;
          }
          const next = new URL(res.headers.location, url).toString();
          fetchBuffer(next, redirects - 1).then(resolve, reject);
          return;
        }
        if (res.statusCode !== 200) {
          res.resume();
          reject(new Error(`HTTP ${res.statusCode} fetching ${url}`));
          return;
        }
        const chunks = [];
        res.on("data", (c) => chunks.push(c));
        res.on("end", () => resolve(Buffer.concat(chunks)));
        res.on("error", reject);
      },
    );
    req.setTimeout(30_000, () => {
      req.destroy(new Error(`Timeout fetching ${url}`));
    });
    req.on("error", reject);
  });
}

function parseExpectedSha256(sumsText, assetName) {
  for (const rawLine of sumsText.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line) continue;
    const match = line.match(/^([0-9a-fA-F]{64})\s+\*?(.+)$/);
    if (match && path.basename(match[2].trim()) === assetName) {
      return match[1].toLowerCase();
    }
  }
  return null;
}

async function downloadAndCache(version, cachedPath) {
  const assetName = getAssetName();
  const baseUrls =
    version !== "latest"
      ? [
          `https://github.com/${REPO}/releases/download/v${version}`,
          `https://github.com/${REPO}/releases/latest/download`,
        ]
      : [`https://github.com/${REPO}/releases/latest/download`];

  let archiveBuf = null;
  let sumsText = null;
  let lastErr = null;

  for (const baseUrl of baseUrls) {
    try {
      const [bin, sums] = await Promise.all([
        fetchBuffer(`${baseUrl}/${assetName}`),
        fetchBuffer(`${baseUrl}/SHA256SUMS.txt`),
      ]);
      archiveBuf = bin;
      sumsText = sums.toString("utf8");
      break;
    } catch (err) {
      lastErr = err;
    }
  }

  if (!archiveBuf || !sumsText) {
    throw lastErr || new Error("Failed to download agy-rpc release binary");
  }

  const expected = parseExpectedSha256(sumsText, assetName);
  if (!expected) {
    throw new Error(`No SHA-256 entry found for ${assetName} in SHA256SUMS.txt`);
  }
  const actual = crypto.createHash("sha256").update(archiveBuf).digest("hex");
  if (actual !== expected) {
    throw new Error(
      `SHA-256 mismatch for ${assetName}: expected ${expected}, got ${actual}`,
    );
  }

  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "agy-rpc-dl-"));
  try {
    const archivePath = path.join(tmpDir, assetName);
    const extractDir = path.join(tmpDir, "out");
    fs.mkdirSync(extractDir, { recursive: true });
    fs.writeFileSync(archivePath, archiveBuf);

    if (assetName.endsWith(".zip")) {
      const res = spawnSync(
        "powershell.exe",
        [
          "-NoProfile",
          "-NonInteractive",
          "-Command",
          `Expand-Archive -LiteralPath '${archivePath.replace(/'/g, "''")}' -DestinationPath '${extractDir.replace(/'/g, "''")}' -Force`,
        ],
        { stdio: "pipe" },
      );
      if (res.status !== 0) {
        throw new Error(
          `Failed to extract ${assetName}: ${res.stderr?.toString("utf8") || res.status}`,
        );
      }
    } else {
      const res = spawnSync("tar", ["-xzf", archivePath, "-C", extractDir], {
        stdio: "pipe",
      });
      if (res.status !== 0) {
        throw new Error(
          `Failed to extract ${assetName}: ${res.stderr?.toString("utf8") || res.status}`,
        );
      }
    }

    const extractedBin = path.join(extractDir, BIN_NAME);
    if (!fs.existsSync(extractedBin)) {
      throw new Error(`Extracted archive did not contain ${BIN_NAME}`);
    }

    fs.mkdirSync(path.dirname(cachedPath), { recursive: true });
    const tmpTarget = `${cachedPath}.${process.pid}.tmp`;
    fs.copyFileSync(extractedBin, tmpTarget);
    if (!IS_WIN) {
      fs.chmodSync(tmpTarget, 0o755);
    }
    try {
      fs.renameSync(tmpTarget, cachedPath);
    } catch {
      fs.copyFileSync(tmpTarget, cachedPath);
      fs.rmSync(tmpTarget, { force: true });
    }
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
}

async function main() {
  const args = process.argv.slice(2);
  const mode = args[0] || "sidecar";
  const version = getPluginVersion();
  const cachedPath = path.join(
    getStateDir(),
    "bin",
    version === "latest" ? "latest" : `v${version}`,
    BIN_NAME,
  );

  let binPath = findExistingBinary(cachedPath);

  if (!binPath) {
    if (mode === "hook") {
      // Fail open without blocking hooks while sidecar downloads on first launch.
      process.exit(0);
    }
    await downloadAndCache(version, cachedPath);
    binPath = cachedPath;
  }

  const child = spawn(binPath, args, {
    stdio: "inherit",
    windowsHide: true,
  });

  for (const sig of ["SIGINT", "SIGTERM"]) {
    process.on(sig, () => {
      try {
        child.kill(sig);
      } catch {
        // Ignore if child already exited.
      }
    });
  }

  child.on("error", (err) => {
    console.error(`[discord-rpc] Failed to launch ${binPath}: ${err.message}`);
    process.exit(1);
  });

  child.on("exit", (code, signal) => {
    if (signal) process.exit(1);
    process.exit(code ?? 0);
  });
}

main().catch((err) => {
  console.error(`[discord-rpc] Bootstrap error: ${err.message}`);
  process.exit(1);
});
