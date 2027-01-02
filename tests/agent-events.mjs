// Exercise the installed hook commands and plugin against a disposable pane.
// No agent binary, credentials or desktop notification service is involved.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import adapter, { MuxRoost } from '../integrations/v1/muxroost.mjs';

const home = mkdtempSync('/tmp/muxroost-events-');
const socket = join(home, 'socket');
const fixture = new URL('../integrations/v1/', import.meta.url);
const mux = (...args) => execFileSync('tmux', ['-S', socket, '-f', '/dev/null', ...args],
  { encoding: 'utf8', timeout: 5000 }).trim();
const marker = () => mux('display-message', '-p', '-t', process.env.TMUX_PANE, '#{@muxroost}');

function check(agent, state) {
  if (state === 'clear') assert.equal(marker(), '');
  else assert.match(marker(), new RegExp('^' + state + ':' + agent + '-[0-9]+$'));
}

delete process.env.TMUX;
delete process.env.TMUX_PANE;
process.env.HOME = home;
try {
  const install = join(home, '.config/muxroost/v1');
  mkdirSync(install, {recursive: true});
  copyFileSync(new URL('status.py', fixture), join(install, 'status.py'));
  const [pid, pane] = mux('new-session', '-d', '-P', '-F', '#{pid} #{pane_id}',
    '-s', 'agent-test', 'sleep 60').split(' ');
  process.env.TMUX = socket + ',' + pid + ',0';
  process.env.TMUX_PANE = pane;
  // Simulate only the Codex parent. Pane selection and writes go to real tmux.
  const tty = mux('display-message', '-p', '-t', pane, '#{pane_tty}').replace(/^\/dev\//, '');
  writeFileSync(join(home, 'ps'), '#!/bin/sh\necho "1 $TEST_TTY codex"\n', {mode: 0o700});
  const codexEnv = {...process.env, PATH: home + ':' + process.env.PATH, TEST_TTY: tty};
  for (const agent of ['codex', 'claude']) {
    const { hooks } = JSON.parse(readFileSync(new URL(agent + '.json', fixture), 'utf8'));
    const events = [
      ['SessionStart', 'idle'], ['UserPromptSubmit', 'working'],
      ['PermissionRequest', 'waiting'], ['PostToolUse', 'working'], ['Stop', 'idle'],
    ];
    if (agent === 'claude') events.push(['Notification', 'waiting'], ['StopFailure', 'error']);
    events.push(['SessionEnd', 'clear']);
    for (const [name, expected] of events) {
      const command = hooks[name][0].hooks[0].command;
      const output = execFileSync('/bin/sh', ['-c', command], {
        env: agent === 'codex' ? codexEnv : process.env,
        input: '{"prompt":"private fixture text"}', encoding: 'utf8', timeout: 5000,
      });
      assert.equal(output, '');
      check(agent, expected);
      if (agent === 'codex' && name === 'UserPromptSubmit') {
        const before = marker();
        for (const event of ['PermissionRequest', 'SessionEnd']) {
          execFileSync('/bin/sh', ['-c', hooks[event][0].hooks[0].command], {
            env: {...codexEnv, TEST_TTY: '?'}, timeout: 5000,
          });
          assert.equal(marker(), before);
        }
      }
    }
  }
  const plugin = await MuxRoost();
  for (const [type, state] of [
    ['session.created', 'idle'], ['session.status', 'working'],
    ['permission.asked', 'waiting'], ['permission.replied', 'working'],
    ['question.asked', 'waiting'], ['question.replied', 'working'],
    ['question.asked', 'waiting'], ['question.rejected', 'working'],
    ['session.idle', 'idle'], ['session.error', 'error'], ['session.deleted', 'clear'],
  ]) {
    const event = {type, properties: {status: {type: 'busy'}, prompt: 'private fixture text'}};
    await plugin.event({event});
    check('opencode', state);
    const before = marker();
    await plugin.event({event});
    assert.equal(marker(), before);
  }
  for (const replaced of [false,true]) {
    let done;
    const finished = new Promise(resolve=>{done=resolve;});
    async function* stream() {
      try {
        yield {type:'permission.asked', data:{sessionID:'main', id:'q'}};
        check('opencode','waiting');
        if (replaced) mux('set-option','-p','-t',pane,'@muxroost','working:opencode-123');
        yield {type:'location.shutdown'};
      } finally { done(); }
    }
    await adapter.setup({event:{subscribe:()=>stream()}});
    await finished;
    await new Promise(resolve=>setImmediate(resolve));
    assert.equal(marker(),replaced ? 'working:opencode-123' : '');
  }
  console.log('Codex, Claude Code and OpenCode pane event checks passed');
} finally {
  try { mux('kill-server'); } catch { /* server already gone */ }
  rmSync(home, {recursive: true, force: true});
}
