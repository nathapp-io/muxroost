import { execFile, execFileSync } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { homedir } from 'node:os';
import { join } from 'node:path';

export const MuxRoost = async () => createAdapter(false);

function createAdapter(streaming) {
  // One tmux marker represents all sessions handled by this plugin instance.
  // Keep only IDs and states. Never forward questions, answers or tool data.
  const sessions = new Map();
  let last = '';
  const totals = {waiting: 0, error: 0, working: 0, idle: 0};
  const aggregate = s => s.requests.size ? 'waiting' : s.state;
  const queue = [];
  let pending;
  let owned;
  // A clear names our last exact marker, so a newer writer keeps its state.
  // Older helpers can still write status with the original argument list.
  function helper(state) {
    const args = [join(homedir(), '.config/muxroost/v1/status.py'), 'opencode', state];
    const options = {timeout: 900, stdio: 'ignore'};
    if (state === 'clear') {
      if (!owned) return;
      args.push(owned);
      owned = undefined;
    } else {
      const id = randomBytes(8).readBigUInt64BE().toString();
      owned = state + ':opencode-' + id;
      options.env = {...process.env, MUXROOST_OPENCODE_ID: id};
    }
    return {args, options};
  }

  function writeSync(state) {
    const call = helper(state);
    if (!call) return;
    try {
      execFileSync('python3', call.args, call.options);
    } catch {
      last = '';
    }
  }

  async function drain() {
    try {
      while (queue.length) {
        const call = helper(queue.shift());
        if (!call) continue;
        await new Promise(resolve => {
          execFile('python3', call.args, call.options, err => {
            if (err && !queue.length) last = '';
            resolve();
          });
        });
      }
    } finally {
      pending = undefined;
    }
  }

  function update({type, data, properties: p = data ?? {}}) {
    const id = p.sessionID ?? p.info?.id ?? '';
    const session = sessions.get(id) ?? {state: 'idle', requests: new Set()};
    const previous = sessions.has(id) && aggregate(session);
    switch (type) {
      case 'session.created':
        break;
      case 'session.execution.started':
        session.state = 'working';
        break;
      case 'session.deleted':
        if (!previous) return false;
        totals[previous]--;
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
      case 'session.execution.succeeded':
      case 'session.execution.interrupted':
      case 'session.execution.failed':
        session.requests.clear();
        session.state = type === 'session.error' || type === 'session.execution.failed' ? 'error' : 'idle';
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
    close: () => writeSync('clear'),
    event: async ({event}) => {
      if (!process.env.TMUX_PANE || !event || !update(event)) return;
      const state = totals.waiting ? 'waiting' : totals.error ? 'error'
        : totals.working ? 'working' : totals.idle ? 'idle' : 'clear';
      if (state === last) return pending;
      last = state;
      // A standalone v2 server may exit immediately after the final event.
      // The stream consumer serializes events, so earlier writes are done.
      if (streaming && ['idle', 'error', 'clear'].includes(state)) {
        writeSync(state);
        return;
      }
      // Keep normal transitions ordered. If the helper falls behind,
      // discard stale intermediate states and retain the current aggregate.
      if (queue.length >= 8) queue.length = 0;
      queue.push(state);
      pending ??= drain();
      return pending;
    },
  };
}

// OpenCode 1 loads server(). OpenCode 2 expects setup() to return before
// dispatching turns, so consume its event stream outside the startup path.
export default {
  id: 'muxroost',
  server: MuxRoost,
  async setup(ctx) {
    if (!process.env.TMUX_PANE) return;
    const plugin = createAdapter(true);
    const events = await ctx.event.subscribe();
    async function consume() {
      try {
        for await (const event of events) {
          if (event.type === 'location.shutdown') break;
          await plugin.event({event});
        }
      } finally {
        plugin.close();
      }
    }
    // A closed event stream must not terminate the host process.
    void consume().catch(() => {});
  },
};
