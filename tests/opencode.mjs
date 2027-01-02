import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import adapter, { MuxRoost } from '../integrations/v1/muxroost.mjs';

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
  const emit = (type, sessionID, extra = {}) =>
    plugin.event({event: {type, properties: {sessionID, ...extra}}});
  const status = (id, type) => emit('session.status', id, {status: {type}});
  const history = () => readFileSync(join(home, 'events'), 'utf8').trim().split('\n').slice(7);
  await status('parent', 'busy');
  await emit('session.created', 'child');
  await status('child', 'busy');
  await emit('question.asked', 'parent', {id: 'q1'});
  await emit('permission.asked', 'child', {id: 'p1'});
  await status('parent', 'busy');
  await emit('question.replied', 'parent', {requestID: 'q1'});
  assert.deepEqual(history(), ['working', 'waiting']);
  await emit('permission.replied', 'child', {requestID: 'p1'});
  await emit('session.idle', 'parent');
  await emit('session.deleted', 'parent');
  assert.deepEqual(history(), ['working', 'waiting', 'working']);
  await emit('question.asked', 'child', {id: 'q2'});
  await emit('question.rejected', 'child', {requestID: 'q2'});
  await status('child', 'idle');
  await emit('session.idle', 'child');
  await status('child', 'retry');
  await emit('session.deleted', 'child');
  assert.deepEqual(history(), ['working', 'waiting', 'working', 'waiting', 'working', 'idle', 'working', 'clear']);
  const before = history().length;
  const burst = Array.from({length: 200}, (_, i) => status('burst', i % 2 ? 'idle' : 'busy'));
  burst.push(emit('question.asked', 'burst', {id: 'question'}));
  await Promise.all(burst);
  assert.ok(history().length - before <= 9);
  assert.equal(history().at(-1), 'waiting');
  await emit('session.deleted', 'burst');
  assert.equal(history().at(-1), 'clear');
  // OpenCode 2 supplies an async stream with data instead of properties.
  assert.equal(adapter.id, 'muxroost');
  assert.equal(adapter.server, MuxRoost);
  const start = history().length;
  let finished;
  const done = new Promise(resolve => { finished = resolve; });
  async function* stream() {
    for (const [type, data] of [
      ['session.created', {}],
      ['session.execution.started', {}],
      ['permission.asked', {id: 'p'}],
      ['session.execution.started', {sessionID:'child'}],
      ['session.execution.succeeded', {sessionID:'child'}],
      ['permission.replied', {requestID:'p'}],
      ['session.execution.succeeded', {}],
      ['session.execution.started', {}],
      ['question.asked', {id:'q'}],
      ['session.execution.interrupted', {}],
      ['session.execution.started', {}],
      ['session.execution.failed', {}],
      ['session.deleted', {sessionID:'child'}],
      ['session.deleted', {}],
    ]) yield {type, data: {sessionID:'main', ...data}};
    finished();
  }
  await adapter.setup({event: {subscribe: () => stream()}});
  await done;
  assert.deepEqual(history().slice(start), [
    'idle','working','waiting','working','idle','working','waiting','idle','working','error','clear',
  ]);
  for (const shutdown of [true, false]) {
    const start = history().length;
    async function* closing() {
      yield {type:'permission.asked', data:{sessionID:'main', id:'q'}};
      if (shutdown) yield {type:'location.shutdown'};
    }
    await adapter.setup({event:{subscribe:()=>closing()}});
    for (let i=0; i<100 && history().length<start+2; i++)
      await new Promise(resolve=>setTimeout(resolve, 20));
    assert.deepEqual(history().slice(start), ['waiting', 'clear']);
  }
  const fresh = await MuxRoost();
  const offset = history().length;
  for (const type of ['session.deleted', 'session.execution.started', 'session.execution.succeeded']) {
    await fresh.event({event: {type, properties: {sessionID: 'new'}}});
  }
  assert.deepEqual(history().slice(offset), ['working', 'idle']);
} finally {
  rmSync(home, {recursive:true,force:true});
}
