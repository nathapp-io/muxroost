import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { MuxRoost } from '../integrations/v1/muxroost.mjs';

const home = mkdtempSync(join(tmpdir(), 'muxroost-hook-'));
try {
  process.env.HOME = home;
  process.env.TMUX_PANE = '%3';
  const dir = join(home, '.config/muxroost/v1');
  mkdirSync(dir, {recursive: true});
  writeFileSync(join(dir, 'status.py'), `
import os,sys,time
assert sys.argv[1] == 'opencode'
if sys.argv[2] == 'working':
    time.sleep(.04)
with open(os.path.join(os.environ['HOME'], 'events'), 'a') as f:
    f.write(sys.argv[2]+'\\n')
`);
  const plugin = await MuxRoost();
  const events = ['session.created', 'session.status', 'permission.asked',
    'permission.asked','permission.replied','session.error','session.idle','session.deleted'];
  await Promise.all(events.map(type => plugin.event({event: {type, properties: {status: {type:'busy'}}}})));
  assert.deepEqual(readFileSync(join(home, 'events'), 'utf8').trim().split('\n'),
    ['idle','working','waiting','working','error','idle','clear']);
} finally {
  rmSync(home, {recursive:true,force:true});
}
