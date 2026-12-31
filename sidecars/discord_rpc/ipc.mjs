import crypto from 'node:crypto';
import net from 'node:net';
import path from 'node:path';

export const OP_HANDSHAKE = 0;
export const OP_FRAME = 1;
export const OP_CLOSE = 2;
export const OP_PING = 3;
export const OP_PONG = 4;

const MAX_FRAME_BYTES = 16 * 1024 * 1024;
const PIPE_SLOTS = 10;

export function encodeFrame(opcode, payload) {
  const body = Buffer.from(
    typeof payload === 'string' ? payload : JSON.stringify(payload),
    'utf8',
  );
  const frame = Buffer.allocUnsafe(8 + body.length);
  frame.writeUInt32LE(opcode, 0);
  frame.writeUInt32LE(body.length, 4);
  body.copy(frame, 8);
  return frame;
}

export function createFrameDecoder(onFrame, onError) {
  let buffer = Buffer.alloc(0);

  return (chunk) => {
    const incoming = Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk);
    buffer = buffer.length === 0 ? incoming : Buffer.concat([buffer, incoming]);

    while (buffer.length >= 8) {
      const opcode = buffer.readUInt32LE(0);
      const length = buffer.readUInt32LE(4);
      if (length > MAX_FRAME_BYTES) {
        buffer = Buffer.alloc(0);
        onError(new Error(`Discord IPC frame too large: ${length} bytes`));
        return;
      }
      if (buffer.length < 8 + length) {
        break;
      }
      const raw = buffer.subarray(8, 8 + length).toString('utf8');
      buffer = buffer.subarray(8 + length);

      let data = null;
      if (raw.length > 0) {
        try {
          data = JSON.parse(raw);
        } catch (err) {
          onError(new Error(`Invalid JSON in Discord IPC frame: ${err.message}`));
          continue;
        }
      }
      onFrame({ opcode, data, raw });
    }
  };
}

export function getCandidatePipePaths(env = process.env, platform = process.platform) {
  const paths = [];
  if (platform === 'win32') {
    for (let i = 0; i < PIPE_SLOTS; i++) {
      paths.push(`\\\\.\\pipe\\discord-ipc-${i}`);
    }
    return paths;
  }

  const bases = new Set();
  for (const key of ['XDG_RUNTIME_DIR', 'TMPDIR', 'TMP', 'TEMP']) {
    const val = env[key];
    if (val && val.trim()) bases.add(val.trim().replace(/\/+$/, ''));
  }
  bases.add('/tmp');

  const subdirs = [
    '',
    'app/com.discordapp.Discord',
    'app/dev.vencord.Vesktop',
    'snap.discord',
  ];

  for (const base of bases) {
    for (const sub of subdirs) {
      const dir = sub ? path.posix.join(base, sub) : base;
      for (let i = 0; i < PIPE_SLOTS; i++) {
        paths.push(path.posix.join(dir, `discord-ipc-${i}`));
      }
    }
  }
  return paths;
}

function tryConnectSocket(pipePath, timeoutMs) {
  return new Promise((resolve, reject) => {
    const socket = net.createConnection(pipePath);
    let settled = false;

    const timer = setTimeout(() => {
      if (settled) return;
      settled = true;
      socket.destroy();
      reject(new Error(`Timed out connecting to ${pipePath}`));
    }, timeoutMs);
    timer.unref();

    const onError = (err) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      socket.destroy();
      reject(err);
    };

    socket.once('error', onError);
    socket.once('connect', () => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      socket.removeListener('error', onError);
      resolve(socket);
    });
  });
}

export class DiscordIpcClient {
  constructor({ clientId, pipePaths = null, connectTimeoutMs = 2000, handshakeTimeoutMs = 5000, onClose = null, onError = null } = {}) {
    this.clientId = String(clientId || '').trim();
    this.pipePaths = pipePaths;
    this.connectTimeoutMs = connectTimeoutMs;
    this.handshakeTimeoutMs = handshakeTimeoutMs;
    this.onClose = onClose;
    this.onError = onError;
    this.socket = null;
    this.pipePath = '';
    this.connected = false;
    this.closing = false;
    this.pending = new Map();
    this.readyWaiter = null;
  }

  async connect() {
    if (!this.clientId) {
      throw new Error('Missing Discord clientId');
    }
    if (this.connected && this.socket && !this.socket.destroyed) {
      return this.pipePath;
    }

    this.closing = false;
    const candidates = this.pipePaths || getCandidatePipePaths();
    let lastError = null;
    let socket = null;
    let activePipe = '';

    for (const candidate of candidates) {
      try {
        socket = await tryConnectSocket(candidate, this.connectTimeoutMs);
        activePipe = candidate;
        break;
      } catch (err) {
        lastError = err;
      }
    }

    if (!socket) {
      throw lastError || new Error('No Discord IPC pipe found');
    }

    this.socket = socket;
    this.pipePath = activePipe;

    const decode = createFrameDecoder(
      (frame) => this.#handleFrame(frame),
      (err) => {
        if (this.onError) this.onError(err);
      },
    );

    socket.on('data', decode);
    socket.on('error', (err) => {
      if (this.onError && !this.closing) this.onError(err);
    });
    socket.once('close', () => {
      const wasClosing = this.closing;
      this.#cleanup('Discord IPC connection closed');
      if (this.onClose && !wasClosing) this.onClose();
    });

    await this.#handshake();
    this.connected = true;
    return this.pipePath;
  }

  #handshake() {
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.readyWaiter = null;
        this.destroy();
        reject(new Error('Timed out waiting for Discord IPC READY'));
      }, this.handshakeTimeoutMs);
      timer.unref();

      this.readyWaiter = {
        resolve: (value) => {
          clearTimeout(timer);
          this.readyWaiter = null;
          resolve(value);
        },
        reject: (err) => {
          clearTimeout(timer);
          this.readyWaiter = null;
          reject(err);
        },
      };

      this.#writeRaw(OP_HANDSHAKE, { v: 1, client_id: this.clientId });
    });
  }

  #handleFrame({ opcode, data, raw }) {
    if (opcode === OP_PING) {
      if (this.socket && !this.socket.destroyed) {
        this.socket.write(encodeFrame(OP_PONG, raw));
      }
      return;
    }

    if (opcode === OP_CLOSE) {
      const wasClosing = this.closing;
      const message = data?.message || 'Discord closed the IPC connection';
      if (this.readyWaiter) {
        this.readyWaiter.reject(new Error(message));
      }
      this.destroy();
      if (this.onClose && !wasClosing) this.onClose(new Error(message));
      return;
    }

    if (opcode !== OP_FRAME) return;

    if (data?.evt === 'READY' && this.readyWaiter) {
      this.readyWaiter.resolve(data);
      return;
    }

    if (data?.evt === 'ERROR' && !data?.nonce && this.readyWaiter) {
      this.readyWaiter.reject(new Error(data?.data?.message || 'Discord IPC error'));
      return;
    }

    const nonce = data?.nonce;
    if (nonce && this.pending.has(nonce)) {
      const waiter = this.pending.get(nonce);
      this.pending.delete(nonce);
      if (data?.evt === 'ERROR') {
        waiter.reject(new Error(data?.data?.message || 'Discord RPC command failed'));
      } else {
        waiter.resolve(data);
      }
    }
  }

  #writeRaw(opcode, payload) {
    if (!this.socket || this.socket.destroyed) {
      throw new Error('Discord IPC socket is not open');
    }
    this.socket.write(encodeFrame(opcode, payload));
  }

  request(cmd, args = {}, timeoutMs = 5000) {
    if (!this.connected || !this.socket || this.socket.destroyed) {
      return Promise.reject(new Error('Discord IPC client is not connected'));
    }

    const nonce = crypto.randomUUID();
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(nonce);
        reject(new Error(`Timed out waiting for ${cmd} response`));
      }, timeoutMs);
      timer.unref();

      this.pending.set(nonce, {
        resolve: (value) => {
          clearTimeout(timer);
          resolve(value);
        },
        reject: (err) => {
          clearTimeout(timer);
          reject(err);
        },
      });

      try {
        this.#writeRaw(OP_FRAME, { cmd, args, nonce });
      } catch (err) {
        clearTimeout(timer);
        this.pending.delete(nonce);
        reject(err);
      }
    });
  }

  setActivity(activity, pid = process.pid) {
    const args = activity ? { pid, activity } : { pid };
    return this.request('SET_ACTIVITY', args);
  }

  clearActivity(pid = process.pid) {
    return this.request('SET_ACTIVITY', { pid });
  }

  async close({ clear = true, pid = process.pid } = {}) {
    this.closing = true;
    if (this.connected && this.socket && !this.socket.destroyed) {
      if (clear) {
        try {
          await Promise.race([
            this.clearActivity(pid),
            new Promise((resolve) => setTimeout(resolve, 400).unref()),
          ]);
        } catch {
          // Best effort cleanup on shutdown.
        }
      }
      try {
        this.#writeRaw(OP_CLOSE, { v: 1, client_id: this.clientId });
      } catch {
        // Ignore write errors while closing.
      }
    }
    this.destroy();
  }

  destroy() {
    this.closing = true;
    if (this.socket && !this.socket.destroyed) {
      this.socket.destroy();
    }
    this.#cleanup('Discord IPC client destroyed');
  }

  #cleanup(reason) {
    this.connected = false;
    this.socket = null;
    if (this.readyWaiter) {
      this.readyWaiter.reject(new Error(reason));
    }
    for (const waiter of this.pending.values()) {
      waiter.reject(new Error(reason));
    }
    this.pending.clear();
  }
}
