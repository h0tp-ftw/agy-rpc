import { buildActivity } from '../../lib/activity.mjs';
import {
  getConfigFilePath,
  getStateDir,
  getStateFilePath,
  isValidClientId,
  loadConfig,
  readJsonSafe,
} from '../../lib/config.mjs';
import { DiscordIpcClient } from './ipc.mjs';

const POLL_INTERVAL_MS = 2000;
const MIN_UPDATE_INTERVAL_MS = 5000;
const INITIAL_RETRY_MS = 2000;
const MAX_RETRY_MS = 15000;

function parseArgs(argv) {
  const opts = {
    dryRun: false,
    once: false,
    clientId: '',
  };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === '--dry-run') {
      opts.dryRun = true;
    } else if (arg === '--once') {
      opts.once = true;
    } else if (arg === '--client-id' && argv[i + 1]) {
      opts.clientId = argv[++i];
    } else if (arg.startsWith('--client-id=')) {
      opts.clientId = arg.slice('--client-id='.length);
    }
  }
  return opts;
}

function log(message) {
  process.stdout.write(`[discord-rpc] ${new Date().toISOString()} ${message}\n`);
}

function logError(message) {
  process.stderr.write(`[discord-rpc] ${new Date().toISOString()} ${message}\n`);
}

class PresenceDaemon {
  constructor(opts) {
    this.opts = opts;
    this.stateDir = getStateDir();
    this.stateFile = getStateFilePath(this.stateDir);
    this.configFile = getConfigFilePath(this.stateDir);
    this.sessionStartSec = Math.floor(Date.now() / 1000);

    this.client = null;
    this.activeClientId = '';
    this.lastSentSignature = '';
    this.lastSendAtMs = 0;
    this.pendingActivity = null;
    this.flushTimer = null;
    this.pollTimer = null;
    this.reconnectTimer = null;
    this.retryDelayMs = INITIAL_RETRY_MS;
    this.waitingLogged = false;
    this.missingIdLogged = false;
    this.stopping = false;
    this.connecting = false;
  }

  getSnapshot() {
    const config = loadConfig({
      stateDir: this.stateDir,
      cliClientId: this.opts.clientId,
    });
    const state = readJsonSafe(this.stateFile);
    const activity = buildActivity({
      state,
      config,
      sessionStartSec: this.sessionStartSec,
      nowMs: Date.now(),
    });
    return { config, state, activity };
  }

  async start() {
    const { config, activity } = this.getSnapshot();

    if (this.opts.dryRun) {
      log(`stateDir=${this.stateDir}`);
      log(`configFile=${this.configFile}`);
      log(`clientIdConfigured=${isValidClientId(config.clientId)}`);
      process.stdout.write(JSON.stringify(activity, null, 2) + '\n');
      return;
    }

    if (this.opts.once) {
      if (!isValidClientId(config.clientId)) {
        throw new Error(
          'Missing or invalid Discord Application Client ID. Pass --client-id, set DISCORD_CLIENT_ID, or add "clientId" to ' +
            this.configFile,
        );
      }
      const client = new DiscordIpcClient({ clientId: config.clientId });
      const pipe = await client.connect();
      log(`Connected to ${pipe}`);
      await client.setActivity(activity);
      log(`Published activity: ${activity.details} | ${activity.state}`);
      await client.close({ clear: false });
      return;
    }

    this.#installSignalHandlers();
    log(`Started (stateDir=${this.stateDir})`);

    await this.#tick();
    this.pollTimer = setInterval(() => {
      void this.#tick();
    }, POLL_INTERVAL_MS);
  }

  #installSignalHandlers() {
    const shutdown = async (signal) => {
      if (this.stopping) return;
      this.stopping = true;
      log(`Shutting down on ${signal}`);
      clearInterval(this.pollTimer);
      clearTimeout(this.flushTimer);
      clearTimeout(this.reconnectTimer);
      if (this.client) {
        await this.client.close({ clear: true });
      }
      process.exit(0);
    };

    process.once('SIGINT', () => { void shutdown('SIGINT'); });
    process.once('SIGTERM', () => { void shutdown('SIGTERM'); });
  }

  async #tick() {
    if (this.stopping) return;

    const { config, activity } = this.getSnapshot();

    if (!isValidClientId(config.clientId)) {
      if (!this.missingIdLogged) {
        this.missingIdLogged = true;
        logError(
          `Waiting for a valid Discord Application Client ID (15-22 digits). Set DISCORD_CLIENT_ID in the plugin setup dialog or "clientId" in ${this.configFile}.`,
        );
      }
      if (this.client) {
        await this.client.close({ clear: true });
        this.client = null;
        this.activeClientId = '';
        this.lastSentSignature = '';
      }
      return;
    }
    this.missingIdLogged = false;

    if (this.client && this.activeClientId !== config.clientId) {
      log('Discord Client ID changed — reconnecting');
      await this.client.close({ clear: true });
      this.client = null;
      this.activeClientId = '';
      this.lastSentSignature = '';
    }

    if (!this.client || !this.client.connected) {
      this.#ensureConnected(config.clientId);
      return;
    }

    this.#scheduleActivity(activity);
  }

  #ensureConnected(clientId) {
    if (this.stopping || this.connecting || this.reconnectTimer) return;
    this.connecting = true;

    const client = new DiscordIpcClient({
      clientId,
      onClose: () => {
        if (this.stopping) return;
        log('Disconnected from Discord IPC; will reconnect');
        this.client = null;
        this.activeClientId = '';
        this.lastSentSignature = '';
        this.#scheduleReconnect();
      },
      onError: (err) => {
        if (this.stopping) return;
        logError(`Discord IPC error: ${err.message}`);
      },
    });

    client.connect()
      .then((pipePath) => {
        if (this.stopping) {
          client.destroy();
          return;
        }
        this.client = client;
        this.activeClientId = clientId;
        this.retryDelayMs = INITIAL_RETRY_MS;
        this.waitingLogged = false;
        this.lastSentSignature = '';
        log(`Connected to Discord IPC (${pipePath})`);

        const { activity } = this.getSnapshot();
        this.#scheduleActivity(activity, true);
      })
      .catch((err) => {
        client.destroy();
        if (!this.waitingLogged) {
          this.waitingLogged = true;
          log(`Discord client not ready (${err.message}); retrying in background`);
        }
        this.#scheduleReconnect();
      })
      .finally(() => {
        this.connecting = false;
      });
  }

  #scheduleReconnect() {
    if (this.stopping || this.reconnectTimer) return;
    const delay = this.retryDelayMs;
    this.retryDelayMs = Math.min(MAX_RETRY_MS, Math.round(delay * 1.5));
    this.reconnectTimer = setTimeout(() => {
      this.reconnectTimer = null;
      void this.#tick();
    }, delay);
    this.reconnectTimer.unref();
  }

  #scheduleActivity(activity, immediate = false) {
    const signature = JSON.stringify(activity);
    if (signature === this.lastSentSignature) return;

    this.pendingActivity = { activity, signature };
    if (this.flushTimer) return;

    const elapsed = Date.now() - this.lastSendAtMs;
    const delay = immediate ? 0 : Math.max(0, MIN_UPDATE_INTERVAL_MS - elapsed);

    this.flushTimer = setTimeout(() => {
      this.flushTimer = null;
      void this.#flushPending();
    }, delay);
    this.flushTimer.unref();
  }

  async #flushPending() {
    if (this.stopping || !this.pendingActivity || !this.client || !this.client.connected) {
      return;
    }

    const { activity, signature } = this.pendingActivity;
    this.pendingActivity = null;
    if (signature === this.lastSentSignature) return;

    try {
      await this.client.setActivity(activity);
      this.lastSentSignature = signature;
      this.lastSendAtMs = Date.now();
    } catch (err) {
      logError(`Failed to update activity: ${err.message}`);
    }
  }
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  const daemon = new PresenceDaemon(opts);
  await daemon.start();
}

main().catch((err) => {
  logError(err.message);
  process.exit(1);
});
