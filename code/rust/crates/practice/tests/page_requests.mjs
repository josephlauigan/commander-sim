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
  return Object.assign((code) => vm.runInContext(code, context), { context });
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

test('a late reply of the same game does not replace a newer state', async () => {
  const replies = [];
  const run = page(() => new Promise((resolve) => replies.push(resolve)));
  const early = run("api('/api/state')"), late = run("api('/api/state')");
  replies[1](response(true, { run: 'a', game_no: 3, last_event: 9 })); await late;
  replies[0](response(true, { run: 'a', game_no: 3, last_event: 5 }));
  assert.equal((await early).data.last_event, 9);
  assert.equal(run('latestState.last_event'), 9);
});

test('a poll that fails is tried again, and stops when another screen has taken over', async () => {
  const timers = [];
  const context = vm.createContext({
    console: { warn() {} }, clearTimeout: () => {}, setTimeout: (fn) => { timers.push(fn); return timers.length; },
  });
  vm.runInContext(`${script.slice(script.indexOf('let pollTimer ='), script.indexOf('async function showLobby'))}
    let tries = 0, down = true;
    async function lobby() { tries++; if (down) throw new TypeError('network'); }
    async function moved() { pollTimer = 99; throw new TypeError('network'); }
    poll(lobby, 1000);`, context);
  await timers[0]();
  assert.equal(timers.length, 2, 'the failed poll was not tried again');
  vm.runInContext('down = false', context);
  await timers[1]();
  assert.equal(vm.runInContext('tries', context), 2);
  assert.equal(timers.length, 2);
  vm.runInContext('poll(moved, 1000)', context);
  await timers[2]();
  assert.equal(timers.length, 3, 'a poll of a screen that is gone came back');
});

test('a reconnected event stream starts the page over only after a server restart', async () => {
  let reloads = 0, run_ = 'a';
  const context = vm.createContext({
    fetch: async () => response(true, { run: run_, game_no: 0 }),
    location: { reload: () => { reloads++; } },
    EventSource: class { close() {} },
  });
  vm.runInContext(`let lastId = 0, source = null;
    ${script.slice(script.indexOf('let gameNo ='), script.indexOf('// ------------------------------------------------------------------ the table'))}
    ${script.slice(script.indexOf('function connect()'), script.indexOf('// ------------------------------------------------------------------ the review'))}
  `, context);
  await vm.runInContext(`api('/api/state')`, context);
  vm.runInContext('connect()', context);
  await vm.runInContext('source.onopen()', context);
  assert.equal(reloads, 0);
  run_ = 'b';
  await vm.runInContext('source.onopen()', context);
  assert.equal(reloads, 1);
});

test('a state poll that finds a restarted server takes it and drops the old run\'s late reply', async () => {
  const replies = [];
  let reloads = 0;
  const run = page(() => new Promise((resolve) => replies.push(resolve)));
  run('var location = {}');
  run.context.location.reload = () => { reloads++; };
  const first = run("api('/api/state')");
  replies[0](response(true, { run: 'a', game_no: 4 })); await first;
  const late = run("api('/api/state')"), fresh = run("api('/api/state')");
  replies[2](response(true, { run: 'b', game_no: 0 })); await fresh;
  replies[1](response(true, { run: 'a', game_no: 4 })); await late;
  assert.equal(run('gameNo'), 0);
  assert.equal(run('latestState.run'), 'b');
  assert.equal(reloads, 1);
});
