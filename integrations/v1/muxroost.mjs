import { execFile } from 'node:child_process';
import { homedir } from 'node:os';
import { join } from 'node:path';

export const MuxRoost = async () => {
  let last = '';
  // Serialize events so a slower earlier write cannot overwrite a later state.
  let pending = Promise.resolve();
  return {
    event: async ({event}) => {
      if (!process.env.TMUX_PANE || !event) return;
      const state = {
        'session.created': 'idle',
        'session.idle': 'idle',
        'session.error': 'error',
        'permission.asked': 'waiting',
        'permission.replied': 'working',
        'session.deleted': 'clear',
      }[event.type] ?? (event.type === 'session.status' &&
                       event.properties?.status?.type === 'busy' ? 'working' : '');
      if (!state || state === last) return;
      last = state;
      pending = pending.then(() => new Promise(resolve => {
        execFile('python3', [join(homedir(), '.config/muxroost/v1/status.py'), 'opencode', state],
          {timeout: 900}, (err) => {
            if (err && last === state) last = '';
            resolve();
          });
      }));
      await pending;
    },
  };
};
