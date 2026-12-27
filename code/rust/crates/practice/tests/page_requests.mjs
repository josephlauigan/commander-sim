// Exercise the served request functions with controlled fetch completions; no browser or packages needed.
import { readFileSync } from 'node:fs';
import vm from 'node:vm';
import assert from 'node:assert/strict';
import { test } from 'node:test';

const script = readFileSync(new URL('../static/app.js', import.meta.url), 'utf8');
function page(fetch) {
  const context = vm.createContext({ fetch });
  vm.runInContext(`
    let pending = { id: 1, request: { kind: 'mulligan' } }, lastId = 1, lastView = null;
    let recentTaps = [], restored = [];
    function renderPrompt() {} function markChoices() {} function logLine() {}
    function onEvent(ev) { pending = ev; restored.push(ev.id); }
    ${script.slice(script.indexOf('let gameNo ='), script.indexOf('// ------------------------------------------------------------------ the table'))}
    ${script.slice(script.indexOf('async function answer('), script.indexOf('const btn ='))}
  `, context);
  return (code) => vm.runInContext(code, context);
}
const response = (ok, data, status = ok ? 200 : 409) => ({ ok, status, json: async () => data });

test('every page mutation carries the displayed game number', async () => {
  const calls = [];
  const run = page(async (path, options) => { calls.push([path, options]); return response(true, {}); });
  run('gameNo = 7');
  for (const route of ['new', 'join', 'load', 'quit', 'save', 'answer', 'undo', 'tryit', 'autopass', 'hint', 'approve']) {
    await run(`api('/api/${route}', {})`);
  }
  assert.ok(calls.every(([, options]) => JSON.parse(options.body).game_no === 7));
});

test('a late state response cannot restore an older game number', async () => {
  const replies = [];
  const run = page(() => new Promise((resolve) => replies.push(resolve)));
  const old = run("api('/api/state')"), newer = run("api('/api/state')");
  replies[1](response(true, { game_no: 2 })); await newer;
  replies[0](response(true, { game_no: 1 })); const result = await old;
  assert.equal(result.data.game_no, 2, 'late response must not render the old game with the new number');
  assert.equal(run('gameNo'), 2);
});

test('a refused answer restores the still-pending prompt', async () => {
  const run = page(async (path) => path === '/api/answer' ? response(false, { error: 'refused' })
    : response(true, { game_no: 0, last_event: 1, pending: { id: 1 }, view: {} }));
  await run('answer(0)');
  assert.equal(run('pending?.id'), 1);
  assert.equal(run('restored.length'), 1);
});

test('a late refusal never overwrites a newer prompt or a later reset', async () => {
  for (const change of ['pending = { id: 3 }; lastId = 3', 'pending = null; lastId = 3']) {
    let release;
    const run = page(async (path) => path === '/api/answer' ? response(false, { error: 'refused' })
      : new Promise((resolve) => { release = resolve; }));
    const answering = run('answer(0)');
    // Let the refused answer begin its state read before delivering newer stream events.
    await new Promise((resolve) => setImmediate(resolve));
    run(change);
    if (release) release(response(true, { game_no: 0, last_event: 1, pending: { id: 1 } }));
    await answering;
    assert.equal(run('restored.length'), 0);
    assert.equal(run('pending?.id'), change.includes('null') ? undefined : 3);
  }
});

test('an old-page refusal never adopts the replacement game', async () => {
  let calls = 0;
  const run = page(async () => { calls++; return response(false, { error: 'another game', old_game: true }); });
  await run('answer(0)');
  assert.equal(calls, 1);
  assert.equal(run('gameNo'), 0);
});
