import { buildStateSnapshot } from '../lib/activity.mjs';
import { getStateFilePath, readJsonSafe, writeJsonAtomic } from '../lib/config.mjs';

const MAX_STDIN_BYTES = 1024 * 1024;

function readStdin() {
  return new Promise((resolve) => {
    const chunks = [];
    let total = 0;
    let settled = false;

    const finish = () => {
      if (settled) return;
      settled = true;
      resolve(Buffer.concat(chunks).toString('utf8'));
    };

    process.stdin.on('data', (chunk) => {
      if (total >= MAX_STDIN_BYTES) return;
      const buf = Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk);
      const remaining = MAX_STDIN_BYTES - total;
      chunks.push(buf.length <= remaining ? buf : buf.subarray(0, remaining));
      total += Math.min(buf.length, remaining);
    });
    process.stdin.on('end', finish);
    process.stdin.on('error', finish);
    setTimeout(finish, 1500).unref();
  });
}

function outputForEvent(eventName) {
  if (eventName === 'Stop') {
    return { decision: 'stop' };
  }
  return {};
}

async function main() {
  let eventName = '';
  try {
    const raw = await readStdin();
    if (!raw.trim()) {
      process.stdout.write('{}\n');
      return;
    }

    const payload = JSON.parse(raw);
    eventName = typeof payload?.hookEventName === 'string' ? payload.hookEventName.trim() : '';

    const stateFile = getStateFilePath();
    const existing = readJsonSafe(stateFile);
    const snapshot = buildStateSnapshot(payload, existing, Date.now());
    writeJsonAtomic(stateFile, snapshot);
  } catch {
    // Fail open: presence updates must never interrupt Antigravity execution.
  }

  process.stdout.write(JSON.stringify(outputForEvent(eventName)) + '\n');
}

await main();
