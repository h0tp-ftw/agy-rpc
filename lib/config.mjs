import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

export const APP_DIR_NAME = 'antigravity-discord-rpc';

export const DEFAULT_CONFIG = Object.freeze({
  clientId: '',
  appLabel: 'Google Antigravity 2',
  largeImage: 'antigravity',
  largeText: 'Google Antigravity 2',
  smallImage: '',
  smallText: '',
  showWorkspace: true,
  showModel: true,
  showAction: true,
  idleTimeoutSeconds: 300,
  idleDetails: 'In Antigravity App',
  idleState: 'Idle — ready for the next task',
  activeDetailsTemplate: 'Working in {workspace}',
  activeDetailsNoWorkspace: 'Agent is working',
  buttons: [],
});

export function getStateDir(env = process.env, platform = process.platform, homeDir = os.homedir()) {
  if (env.AGY_RPC_STATE_DIR && env.AGY_RPC_STATE_DIR.trim()) {
    return env.AGY_RPC_STATE_DIR.trim();
  }
  if (platform === 'win32') {
    const appData = env.APPDATA || path.join(homeDir, 'AppData', 'Roaming');
    return path.join(appData, APP_DIR_NAME);
  }
  if (platform === 'darwin') {
    return path.join(homeDir, 'Library', 'Application Support', APP_DIR_NAME);
  }
  const xdgState = env.XDG_STATE_HOME || path.join(homeDir, '.local', 'state');
  return path.join(xdgState, APP_DIR_NAME);
}

export function getStateFilePath(stateDir = getStateDir()) {
  return path.join(stateDir, 'state.json');
}

export function getConfigFilePath(stateDir = getStateDir()) {
  return path.join(stateDir, 'config.json');
}

export function ensureDir(dirPath) {
  fs.mkdirSync(dirPath, { recursive: true });
}

export function readJsonSafe(filePath) {
  try {
    const raw = fs.readFileSync(filePath, 'utf8').replace(/^\uFEFF/, '');
    if (!raw.trim()) return null;
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === 'object' ? parsed : null;
  } catch {
    return null;
  }
}

export function writeJsonAtomic(filePath, value) {
  const dir = path.dirname(filePath);
  ensureDir(dir);
  const tmpPath = `${filePath}.${process.pid}.${Date.now()}.tmp`;
  fs.writeFileSync(tmpPath, JSON.stringify(value, null, 2) + '\n', 'utf8');
  try {
    fs.renameSync(tmpPath, filePath);
  } catch {
    // Fallback for occasional Windows file-lock races during concurrent writes.
    fs.copyFileSync(tmpPath, filePath);
    try {
      fs.unlinkSync(tmpPath);
    } catch {
      // Ignore cleanup failures.
    }
  }
}

export function isValidClientId(value) {
  return typeof value === 'string' && /^\d{15,22}$/.test(value.trim());
}

export function loadConfig({ stateDir = getStateDir(), env = process.env, cliClientId = '' } = {}) {
  const fileConfig = readJsonSafe(getConfigFilePath(stateDir)) || {};
  const merged = {
    ...DEFAULT_CONFIG,
    ...fileConfig,
  };

  const envClientId = typeof env.DISCORD_CLIENT_ID === 'string' ? env.DISCORD_CLIENT_ID.trim() : '';
  const argClientId = typeof cliClientId === 'string' ? cliClientId.trim() : '';
  const fileClientId = typeof fileConfig.clientId === 'string' ? fileConfig.clientId.trim() : '';

  merged.clientId = argClientId || fileClientId || envClientId;
  merged.idleTimeoutSeconds = clampInt(merged.idleTimeoutSeconds, 15, 86400, DEFAULT_CONFIG.idleTimeoutSeconds);
  merged.showWorkspace = Boolean(merged.showWorkspace);
  merged.showModel = Boolean(merged.showModel);
  merged.showAction = Boolean(merged.showAction);
  merged.buttons = Array.isArray(merged.buttons) ? merged.buttons : [];

  return merged;
}

function clampInt(value, min, max, fallback) {
  const num = Number(value);
  if (!Number.isFinite(num)) return fallback;
  return Math.min(max, Math.max(min, Math.round(num)));
}
