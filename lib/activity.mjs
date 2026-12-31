import path from 'node:path';

export const DISCORD_TEXT_MIN = 2;
export const DISCORD_TEXT_MAX = 128;
export const DISCORD_BUTTON_LABEL_MAX = 32;
export const DISCORD_BUTTON_URL_MAX = 512;
export const DISCORD_MAX_BUTTONS = 2;

const TOOL_LABELS = [
  { pattern: /^(read_file|view_file|view_file_outline|view_code_item|read_resource)$/, label: 'Reading files' },
  { pattern: /^(write_file|edit_file|replace_file_content|multi_replace_file_content|delete_file)$/, label: 'Editing code' },
  { pattern: /^(run_command|manage_task|send_command_input)$/, label: 'Running commands' },
  { pattern: /^(search_web|fetch_url|read_url)$/, label: 'Searching the web' },
  { pattern: /^(grep_search|find_by_name|list_dir)$/, label: 'Exploring codebase' },
  { pattern: /^(invoke_subagent|send_message|manage_subagents|swarm|run_workflow)$/, label: 'Orchestrating agents' },
  { pattern: /^browser_/, label: 'Using browser agent' },
  { pattern: /^(call_mcp_tool|list_resources)$/, label: 'Calling MCP tools' },
  { pattern: /^(ask_question|update_steps|update_focus)$/, label: 'Planning next steps' },
];

export function sanitizeText(value, maxLen = DISCORD_TEXT_MAX) {
  if (typeof value !== 'string') return '';
  const cleaned = value.replace(/[\r\n\t]+/g, ' ').replace(/\s{2,}/g, ' ').trim();
  if (cleaned.length < DISCORD_TEXT_MIN) return '';
  if (cleaned.length <= maxLen) return cleaned;
  return `${cleaned.slice(0, Math.max(1, maxLen - 1)).trimEnd()}…`;
}

export function extractWorkspaceName(workspacePaths) {
  if (!Array.isArray(workspacePaths) || workspacePaths.length === 0) return '';
  const first = workspacePaths[0];
  if (typeof first !== 'string' || !first.trim()) return '';
  const normalized = first.trim().replace(/[\\/]+$/, '');
  const base = path.win32.basename(normalized) || path.posix.basename(normalized);
  return sanitizeText(base, 64);
}

export function formatModelName(rawModel) {
  if (typeof rawModel !== 'string') return '';
  const trimmed = rawModel.trim();
  if (!trimmed) return '';
  if (/^auto$/i.test(trimmed)) return 'Auto';

  const parts = trimmed
    .split(/[-_\s]+/)
    .filter(Boolean)
    .map((token) => {
      if (/^\d+(\.\d+)*$/.test(token)) return token;
      if (/^xhigh$/i.test(token)) return 'XHigh';
      if (/^(low|medium|high|flash|lite|pro|ultra|mini|nano)$/i.test(token)) {
        return token[0].toUpperCase() + token.slice(1).toLowerCase();
      }
      return token[0].toUpperCase() + token.slice(1);
    });

  if (parts.length === 0) return '';
  const last = parts[parts.length - 1];
  const effortSet = new Set(['Low', 'Medium', 'High', 'XHigh']);
  if (parts.length > 1 && effortSet.has(last)) {
    return `${parts.slice(0, -1).join(' ')} (${last})`;
  }
  return parts.join(' ');
}

export function describeToolAction(toolName) {
  if (typeof toolName !== 'string') return '';
  const normalized = toolName.trim().toLowerCase();
  if (!normalized) return '';
  for (const entry of TOOL_LABELS) {
    if (entry.pattern.test(normalized)) {
      return entry.label;
    }
  }
  return 'Running a tool';
}

export function normalizeAssetKey(value) {
  if (typeof value !== 'string') return '';
  const trimmed = value.trim();
  if (!trimmed) return '';
  if (/^(https?:\/\/|mp:)/i.test(trimmed)) {
    return trimmed.slice(0, 313);
  }
  return trimmed.toLowerCase().slice(0, 313);
}

export function sanitizeButtons(buttons) {
  if (!Array.isArray(buttons)) return [];
  const valid = [];
  for (const btn of buttons) {
    if (valid.length >= DISCORD_MAX_BUTTONS) break;
    if (!btn || typeof btn !== 'object') continue;
    const label = sanitizeText(btn.label, DISCORD_BUTTON_LABEL_MAX);
    const url = typeof btn.url === 'string' ? btn.url.trim() : '';
    if (!label || !url || url.length > DISCORD_BUTTON_URL_MAX) continue;
    if (!/^https?:\/\/\S+$/i.test(url)) continue;
    valid.push({ label, url });
  }
  return valid;
}

export function buildStateSnapshot(eventPayload, existingState = null, nowMs = Date.now()) {
  const eventName = typeof eventPayload?.hookEventName === 'string' ? eventPayload.hookEventName.trim() : '';
  const workspaceName = extractWorkspaceName(eventPayload?.workspacePaths) || existingState?.workspaceName || '';
  const modelName = typeof eventPayload?.modelName === 'string' && eventPayload.modelName.trim()
    ? eventPayload.modelName.trim()
    : (existingState?.modelName || '');
  const conversationId = typeof eventPayload?.conversationId === 'string' && eventPayload.conversationId.trim()
    ? eventPayload.conversationId.trim()
    : (existingState?.conversationId || '');

  let status = 'working';
  let action = existingState?.action || 'Thinking';

  if (eventName === 'SessionStart') {
    status = 'idle';
    action = 'Session started';
  } else if (eventName === 'Stop') {
    status = 'idle';
    action = '';
  } else if (eventName === 'PostToolUse') {
    status = 'working';
    const toolName = eventPayload?.toolCall?.name || '';
    action = describeToolAction(toolName) || 'Running a tool';
  } else if (eventName === 'PreInvocation') {
    status = 'working';
    action = 'Thinking';
  } else if (eventName === 'PostInvocation') {
    status = 'working';
    action = existingState?.action || 'Thinking';
  }

  return {
    version: 1,
    status,
    eventName,
    action,
    workspaceName,
    modelName,
    conversationId,
    updatedAt: nowMs,
  };
}

export function buildActivity({
  state = null,
  config,
  sessionStartSec,
  nowMs = Date.now(),
}) {
  const idleTimeoutMs = (config.idleTimeoutSeconds ?? 300) * 1000;
  const ageMs = state?.updatedAt ? Math.max(0, nowMs - Number(state.updatedAt)) : Infinity;
  const isActive = Boolean(state && state.status === 'working' && ageMs <= idleTimeoutMs);

  let details = '';
  let stateLine = '';

  if (isActive) {
    if (config.showWorkspace && state.workspaceName) {
      details = config.activeDetailsTemplate.replace('{workspace}', state.workspaceName);
    } else {
      details = config.activeDetailsNoWorkspace;
    }

    const parts = [];
    if (config.showAction && state.action) {
      parts.push(state.action);
    }
    if (config.showModel && state.modelName) {
      const prettyModel = formatModelName(state.modelName);
      if (prettyModel) parts.push(prettyModel);
    }
    stateLine = parts.join(' · ') || 'Active session';
  } else {
    details = config.idleDetails;
    if (config.showWorkspace && state?.workspaceName && ageMs <= idleTimeoutMs * 4) {
      stateLine = `Workspace: ${state.workspaceName}`;
    } else {
      stateLine = config.idleState;
    }
  }

  const activity = {
    details: sanitizeText(details, DISCORD_TEXT_MAX) || 'In Antigravity App',
    state: sanitizeText(stateLine, DISCORD_TEXT_MAX) || 'Active session',
    timestamps: {
      start: Math.floor(sessionStartSec),
    },
  };

  const largeImage = normalizeAssetKey(config.largeImage);
  const smallImage = normalizeAssetKey(config.smallImage);
  if (largeImage || smallImage) {
    activity.assets = {};
    if (largeImage) {
      activity.assets.large_image = largeImage;
      const largeText = sanitizeText(config.largeText || config.appLabel, DISCORD_TEXT_MAX);
      if (largeText) activity.assets.large_text = largeText;
    }
    if (smallImage) {
      activity.assets.small_image = smallImage;
      const smallText = sanitizeText(config.smallText, DISCORD_TEXT_MAX);
      if (smallText) activity.assets.small_text = smallText;
    }
  }

  const buttons = sanitizeButtons(config.buttons);
  if (buttons.length > 0) {
    activity.buttons = buttons;
  }

  return activity;
}
