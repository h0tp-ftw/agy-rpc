import assert from 'node:assert/strict';
import fs from 'node:fs';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { execFileSync } from 'node:child_process';

import {
  buildActivity,
  buildStateSnapshot,
  describeToolAction,
  extractWorkspaceName,
  formatModelName,
  normalizeAssetKey,
  sanitizeButtons,
  sanitizeText,
} from '../lib/activity.mjs';
import { DEFAULT_CONFIG, getStateFilePath, isValidClientId, loadConfig } from '../lib/config.mjs';
import {
  OP_CLOSE,
  OP_FRAME,
  OP_HANDSHAKE,
  OP_PING,
  OP_PONG,
  DiscordIpcClient,
  createFrameDecoder,
  encodeFrame,
  getCandidatePipePaths,
} from '../sidecars/discord_rpc/ipc.mjs';

test('formatModelName prettifies slugs and effort tiers', () => {
  assert.equal(formatModelName('auto'), 'Auto');
  assert.equal(formatModelName('gemini-3.6-flash-medium'), 'Gemini 3.6 Flash (Medium)');
  assert.equal(formatModelName('gemini-4-neon-xhigh'), 'Gemini 4 Neon (XHigh)');
  assert.equal(formatModelName('claude_sonnet_4'), 'Claude Sonnet 4');
  assert.equal(formatModelName(''), '');
});

test('extractWorkspaceName handles Windows and POSIX paths without leaking full paths', () => {
  assert.equal(extractWorkspaceName(['c:\\Users\\alice\\Documents\\Code\\agy-rpc\\']), 'agy-rpc');
  assert.equal(extractWorkspaceName(['/home/alice/repos/my-project']), 'my-project');
  assert.equal(extractWorkspaceName([]), '');
});

test('describeToolAction maps tool names to safe generic categories', () => {
  assert.equal(describeToolAction('edit_file'), 'Editing code');
  assert.equal(describeToolAction('run_command'), 'Running commands');
  assert.equal(describeToolAction('browser_click'), 'Using browser agent');
  assert.equal(describeToolAction('call_mcp_tool'), 'Calling MCP tools');
  assert.equal(describeToolAction('unknown_secret_tool'), 'Running a tool');
});

test('sanitizeText strips newlines and enforces Discord limits', () => {
  assert.equal(sanitizeText('a'), '');
  assert.equal(sanitizeText('line1\nline2\t\tline3'), 'line1 line2 line3');
  const longText = 'x'.repeat(200);
  const clamped = sanitizeText(longText, 128);
  assert.equal(clamped.length, 128);
  assert.ok(clamped.endsWith('…'));
});

test('normalizeAssetKey lowercases keys and preserves URLs', () => {
  assert.equal(normalizeAssetKey('Antigravity_Logo'), 'antigravity_logo');
  assert.equal(normalizeAssetKey('https://example.com/Logo.PNG'), 'https://example.com/Logo.PNG');
  assert.equal(normalizeAssetKey('mp:external/abc/Logo.png'), 'mp:external/abc/Logo.png');
});

test('sanitizeButtons caps at 2 valid http/https buttons', () => {
  const buttons = sanitizeButtons([
    { label: 'One', url: 'https://antigravity.google' },
    { label: 'Bad', url: 'javascript:alert(1)' },
    { label: 'A'.repeat(40), url: 'https://example.com/two' },
    { label: 'Three', url: 'https://example.com/three' },
  ]);
  assert.equal(buttons.length, 2);
  assert.equal(buttons[0].label, 'One');
  assert.equal(buttons[1].label.length, 32);
});

test('buildStateSnapshot never stores prompts, commands, or full paths', () => {
  const state = buildStateSnapshot(
    {
      hookEventName: 'PostToolUse',
      conversationId: 'conv-1',
      workspacePaths: ['C:\\secret\\dir\\cool-app'],
      modelName: 'gemini-4-neon-high',
      lastUserInput: 'super secret prompt',
      toolCall: {
        name: 'run_command',
        args: { CommandLine: 'echo secret-token' },
      },
    },
    null,
    1000,
  );
  const serialized = JSON.stringify(state);
  assert.equal(state.status, 'working');
  assert.equal(state.workspaceName, 'cool-app');
  assert.equal(state.action, 'Running commands');
  assert.ok(!serialized.includes('super secret prompt'));
  assert.ok(!serialized.includes('secret-token'));
  assert.ok(!serialized.includes('C:\\secret\\dir'));
});

test('buildActivity switches to idle after timeout and keeps epoch seconds', () => {
  const nowMs = 1_760_000_000_000;
  const active = buildActivity({
    state: {
      status: 'working',
      workspaceName: 'agy-rpc',
      modelName: 'gemini-4-neon-xhigh',
      action: 'Editing code',
      updatedAt: nowMs - 10_000,
    },
    config: DEFAULT_CONFIG,
    sessionStartSec: Math.floor((nowMs - 60_000) / 1000),
    nowMs,
  });
  assert.equal(active.details, 'Working in agy-rpc');
  assert.equal(active.state, 'Editing code · Gemini 4 Neon (XHigh)');
  assert.equal(String(active.timestamps.start).length, 10);
  assert.equal(active.assets.large_image, 'antigravity');

  const stale = buildActivity({
    state: {
      status: 'working',
      workspaceName: 'agy-rpc',
      modelName: 'gemini-4-neon-xhigh',
      action: 'Editing code',
      updatedAt: nowMs - (DEFAULT_CONFIG.idleTimeoutSeconds + 5) * 1000,
    },
    config: DEFAULT_CONFIG,
    sessionStartSec: Math.floor((nowMs - 600_000) / 1000),
    nowMs,
  });
  assert.equal(stale.details, 'In Antigravity App');
  assert.equal(stale.state, 'Workspace: agy-rpc');
});

test('buildActivity omits assets when image keys are empty', () => {
  const activity = buildActivity({
    state: null,
    config: { ...DEFAULT_CONFIG, largeImage: '', smallImage: '' },
    sessionStartSec: 1_760_000_000,
    nowMs: 1_760_000_000_000,
  });
  assert.equal('assets' in activity, false);
});

test('isValidClientId and loadConfig resolve precedence properly', () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'agy-rpc-cfg-'));
  try {
    assert.equal(isValidClientId('123456789012345678'), true);
    assert.equal(isValidClientId('not-an-id'), false);
    assert.equal(isValidClientId('12345'), false);

    fs.writeFileSync(
      path.join(tmpDir, 'config.json'),
      '\uFEFF' + JSON.stringify({ clientId: '222222222222222222', showModel: false, idleTimeoutSeconds: 5 }),
    );
    const fromFile = loadConfig({ stateDir: tmpDir, env: { DISCORD_CLIENT_ID: '111111111111111111' } });
    assert.equal(fromFile.clientId, '222222222222222222');
    assert.equal(fromFile.showModel, false);
    assert.equal(fromFile.idleTimeoutSeconds, 15);

    const fromCli = loadConfig({ stateDir: tmpDir, env: {}, cliClientId: '333333333333333333' });
    assert.equal(fromCli.clientId, '333333333333333333');
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test('createFrameDecoder handles split headers and coalesced frames', () => {
  const frames = [];
  const errors = [];
  const decode = createFrameDecoder((f) => frames.push(f), (e) => errors.push(e));

  const combined = Buffer.concat([
    encodeFrame(OP_FRAME, { evt: 'READY', idx: 1 }),
    encodeFrame(OP_PING, { ping: true }),
  ]);

  decode(combined.subarray(0, 3));
  decode(combined.subarray(3, 10));
  decode(combined.subarray(10));

  assert.equal(errors.length, 0);
  assert.equal(frames.length, 2);
  assert.equal(frames[0].opcode, OP_FRAME);
  assert.equal(frames[0].data.idx, 1);
  assert.equal(frames[1].opcode, OP_PING);
});

test('getCandidatePipePaths returns platform-appropriate IPC paths', () => {
  const winPaths = getCandidatePipePaths({}, 'win32');
  assert.equal(winPaths[0], '\\\\.\\pipe\\discord-ipc-0');
  assert.equal(winPaths.length, 10);

  const linuxPaths = getCandidatePipePaths({ XDG_RUNTIME_DIR: '/run/user/1000' }, 'linux');
  assert.ok(linuxPaths.includes('/run/user/1000/discord-ipc-0'));
  assert.ok(linuxPaths.includes('/run/user/1000/app/dev.vencord.Vesktop/discord-ipc-0'));
});

test('DiscordIpcClient completes handshake, handles PING/PONG, SET_ACTIVITY, and close', async () => {
  const pipePath = process.platform === 'win32'
    ? `\\\\.\\pipe\\agy-rpc-test-${process.pid}-${Date.now()}`
    : path.join(os.tmpdir(), `agy-rpc-test-${process.pid}-${Date.now()}.sock`);

  const received = [];
  let sawPong = false;

  const server = net.createServer((socket) => {
    const decode = createFrameDecoder(
      ({ opcode, data }) => {
        received.push({ opcode, data });
        if (opcode === OP_HANDSHAKE) {
          socket.write(encodeFrame(OP_FRAME, { cmd: 'DISPATCH', evt: 'READY', data: { v: 1 } }));
          socket.write(encodeFrame(OP_PING, { nonce: 'p1' }));
        } else if (opcode === OP_PONG) {
          sawPong = data?.nonce === 'p1';
        } else if (opcode === OP_FRAME && data?.cmd === 'SET_ACTIVITY') {
          socket.write(encodeFrame(OP_FRAME, { cmd: 'SET_ACTIVITY', evt: null, nonce: data.nonce, data: data.args.activity || null }));
        }
      },
      (err) => { throw err; },
    );
    socket.on('data', decode);
  });

  await new Promise((resolve) => server.listen(pipePath, resolve));

  try {
    const client = new DiscordIpcClient({
      clientId: '123456789012345678',
      pipePaths: [pipePath],
    });
    const connected = await client.connect();
    assert.equal(connected, pipePath);

    await client.setActivity({ details: 'Testing RPC', state: 'Mock pipe' });
    await client.close({ clear: true });

    await new Promise((resolve) => setTimeout(resolve, 50));

    assert.equal(sawPong, true);
    assert.equal(received[0].opcode, OP_HANDSHAKE);
    assert.equal(received[0].data.client_id, '123456789012345678');

    const setFrames = received.filter((r) => r.opcode === OP_FRAME && r.data?.cmd === 'SET_ACTIVITY');
    assert.equal(setFrames.length, 2);
    assert.equal(setFrames[0].data.args.activity.details, 'Testing RPC');
    assert.equal('activity' in setFrames[1].data.args, false);

    assert.equal(received[received.length - 1].opcode, OP_CLOSE);
  } finally {
    await new Promise((resolve) => server.close(resolve));
  }
});

test('hook.mjs updates state atomically and returns valid Stop output', () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'agy-rpc-hook-'));
  try {
    const hookPath = path.resolve('scripts/hook.mjs');
    const env = { ...process.env, AGY_RPC_STATE_DIR: tmpDir };

    const out1 = execFileSync(process.execPath, [hookPath], {
      env,
      input: JSON.stringify({
        hookEventName: 'PreInvocation',
        conversationId: 'c1',
        workspacePaths: ['C:\\code\\agy-rpc'],
        modelName: 'gemini-4-neon-xhigh',
      }),
      encoding: 'utf8',
    });
    assert.deepEqual(JSON.parse(out1), {});

    const state1 = JSON.parse(fs.readFileSync(getStateFilePath(tmpDir), 'utf8'));
    assert.equal(state1.status, 'working');
    assert.equal(state1.workspaceName, 'agy-rpc');
    assert.equal(state1.action, 'Thinking');

    const out2 = execFileSync(process.execPath, [hookPath], {
      env,
      input: JSON.stringify({ hookEventName: 'Stop', terminationReason: 'NO_TOOL_CALL' }),
      encoding: 'utf8',
    });
    assert.deepEqual(JSON.parse(out2), { decision: 'stop' });

    const state2 = JSON.parse(fs.readFileSync(getStateFilePath(tmpDir), 'utf8'));
    assert.equal(state2.status, 'idle');
    assert.equal(state2.workspaceName, 'agy-rpc');
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});
