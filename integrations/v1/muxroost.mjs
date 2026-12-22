import { execFile } from 'node:child_process';
import { homedir } from 'node:os';
import { join } from 'node:path';

export const MuxRoost = async () => {
  let last = '';
  return {
    event: async ({event}) => {
      if (!process.env.TMUX_PANE || !event) return;
      const state = {
        'session.idle': 'idle',
        'session.error': 'error',
        'permission.asked': 'waiting',
        'permission.replied': 'working',
        'session.deleted': 'clear',
      }[event.type] ?? (event.type === 'session.status' &&
                       event.properties?.status?.type === 'busy' ? 'working' : '');
      if (!state || state === last) return;
      last = state;
      await new Promise(resolve => {
        execFile('python3', [join(homedir(), '.config/muxroost/v1/status.py'), 'opencode', state],
          {timeout: 900}, () => resolve());
      });
    },
  };
};
