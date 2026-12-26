import { execFile } from 'node:child_process';
import { homedir } from 'node:os';
import { join } from 'node:path';

export const MuxRoost = async () => {
  // One tmux marker represents all sessions handled by this plugin instance.
  // Keep only IDs and states. Never forward questions, answers or tool data.
  const sessions = new Map();
  let last = '';
  const totals = {waiting: 0, error: 0, working: 0, idle: 0};
  const aggregate = s => s.requests.size ? 'waiting' : s.state;
  const queue = [];
  let pending;

  async function drain() {
    try {
      while (queue.length) {
        const state = queue.shift();
        await new Promise(resolve => {
          execFile('python3', [join(homedir(), '.config/muxroost/v1/status.py'), 'opencode', state],
            {timeout: 900}, err => {
              if (err && !queue.length) last = '';
              resolve();
            });
        });
      }
    } finally {
      pending = undefined;
    }
  }

  function update({type, properties: p = {}}) {
    const id = p.sessionID ?? p.info?.id ?? '';
    const session = sessions.get(id) ?? {state: 'idle', requests: new Set()};
    const previous = sessions.has(id) && aggregate(session);
    switch (type) {
      case 'session.created':
        break;
      case 'session.deleted':
        if (previous) totals[previous]--;
        sessions.delete(id);
        return true;
      case 'permission.asked':
      case 'question.asked':
        session.requests.add(p.id ?? type.split('.')[0]);
        session.state = 'working';
        break;
      case 'permission.replied':
      case 'question.replied':
      case 'question.rejected':
        if (!session.requests.delete(p.requestID ?? type.split('.')[0])) return false;
        break;
      case 'session.status':
        if (['busy', 'retry'].includes(p.status?.type)) {
          session.state = 'working';
          break;
        }
        if (p.status?.type !== 'idle') return false;
        // fall through
      case 'session.idle':
      case 'session.error':
        session.requests.clear();
        session.state = type === 'session.error' ? 'error' : 'idle';
        break;
      default:
        return false;
    }
    if (previous) totals[previous]--;
    totals[aggregate(session)]++;
    sessions.set(id, session);
    return true;
  }

  return {
    event: async ({event}) => {
      if (!process.env.TMUX_PANE || !event || !update(event)) return;
      const state = totals.waiting ? 'waiting' : totals.error ? 'error'
        : totals.working ? 'working' : totals.idle ? 'idle' : 'clear';
      if (state === last) return pending;
      last = state;
      // Keep normal transitions ordered. If the helper falls behind,
      // discard stale intermediate states and retain the current aggregate.
      if (queue.length >= 8) queue.length = 0;
      queue.push(state);
      pending ??= drain();
      return pending;
    },
  };
};
