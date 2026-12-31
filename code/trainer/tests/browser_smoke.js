// Drives the page in headless Chrome with real clicks and key presses. No packages:
// it serves the folder itself and talks to Chrome over --remote-debugging-pipe.
//
//   node code/trainer/tests/browser_smoke.js [--fixture] [--shots DIR]
//
// --fixture serves tests/fixture_deck.json in place of the shipped deck.
// --shots DIR writes screenshots. CHROME names the browser (default google-chrome).
'use strict';

const assert = require('node:assert/strict');
const { spawn } = require('node:child_process');
const fs = require('node:fs');
const http = require('node:http');
const os = require('node:os');
const path = require('node:path');

const ROOT = path.join(__dirname, '..');
const useFixture = process.argv.includes('--fixture');
const shotsAt = process.argv.indexOf('--shots');
const SHOTS = shotsAt > 0 ? process.argv[shotsAt + 1] : null;
const FIXTURE = JSON.parse(fs.readFileSync(path.join(__dirname, 'fixture_deck.json'), 'utf8'));
const DECK = useFixture ? FIXTURE
  : JSON.parse(fs.readFileSync(path.join(ROOT, 'decks', 'lurrus.json'), 'utf8'));
const KEY = 'piloting-trainer:v1:' + DECK.key;
// A second deck for the picker: the fixture with two partner commanders.
const SECOND = Object.assign({}, FIXTURE, {
  key: 'test_partners', name: 'Test partners', commander: 'Test Commander and Test Piece A',
});
const SECOND_KEY = 'piloting-trainer:v1:' + SECOND.key;
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.json': 'application/json' };
const served = { two: false, broken: false, pictures: null, requests: [] };
// Every card of the deck has a picture, and the first card two sides; "lost" ones do not load.
const PICTURE = 'data:image/webp;base64,UklGRjAAAABXRUJQVlA4ICQAAABwAQCdASoIAAsAAUAmJYwCdAFAAAD+8U2sCStWbpyzOFefAAA=';
const picturesFor = (src) => Object.fromEntries(DECK.cards.map((c, i) => [c.name, i ? [src] : [src, src]]));

// Deck files the server makes up, so the tests do not depend on a second shipped deck.
function virtual(url) {
  const entry = (d) => ({ key: d.key, name: d.name });
  if (url === '/decks/index.json' && (served.two || served.broken || useFixture)) {
    return served.two ? [entry(DECK), entry(SECOND)] : [entry(DECK)];
  }
  if (served.broken && url === '/decks/' + DECK.key + '.json') return { key: DECK.key, name: DECK.name, cards: [] };
  if (useFixture && url === '/decks/' + FIXTURE.key + '.json') return FIXTURE;
  if (served.two && url === '/decks/' + SECOND.key + '.json') return SECOND;
  return null;
}

function serve() {
  const server = http.createServer((req, res) => {
    const url = new URL(req.url, 'http://x').pathname;
    served.requests.push(url);
    // null: no pictures, as in a fresh checkout; "late": they never arrive
    if (url.startsWith('/images/')) {
      if (served.pictures === 'late') return;
      res.writeHead(served.pictures ? 200 : 404, { 'content-type': TYPES['.json'] });
      res.end(served.pictures ? JSON.stringify(picturesFor(
        served.pictures === 'lost' ? 'data:image/webp;base64,AAAA' : PICTURE)) : '');
      return;
    }
    const made = virtual(url);
    if (made) {
      res.writeHead(200, { 'content-type': TYPES['.json'] });
      res.end(JSON.stringify(made));
      return;
    }
    const file = path.join(ROOT, path.normalize(url === '/' ? 'index.html' : url));
    fs.readFile(file, (err, body) => {
      res.writeHead(err ? 404 : 200, { 'content-type': (TYPES[path.extname(file)] || 'text/plain') + '; charset=utf-8' });
      res.end(err ? 'not found' : body);
    });
  });
  return new Promise((done) => server.listen(0, '127.0.0.1', () => done(server)));
}

function browser() {
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'trainer-chrome-'));
  const child = spawn(process.env.CHROME || 'google-chrome', [
    '--headless=new', '--remote-debugging-pipe', '--no-first-run', '--hide-scrollbars',
    '--user-data-dir=' + profile, 'about:blank',
  ], { stdio: ['ignore', 'ignore', 'ignore', 'pipe', 'pipe'] });
  let id = 0;
  let buffer = '';
  const waiting = new Map();
  const listeners = [];
  child.stdio[4].setEncoding('utf8');
  child.stdio[4].on('data', (chunk) => {
    buffer += chunk;
    let at;
    while ((at = buffer.indexOf('\0')) >= 0) {
      const message = JSON.parse(buffer.slice(0, at));
      buffer = buffer.slice(at + 1);
      if (message.id && waiting.has(message.id)) {
        const { resolve, reject } = waiting.get(message.id);
        waiting.delete(message.id);
        if (message.error) reject(new Error(message.error.message));
        else resolve(message.result);
      } else if (message.method) listeners.forEach((l) => l(message));
    }
  });
  const send = (method, params, sessionId) => new Promise((resolve, reject) => {
    id += 1;
    waiting.set(id, { resolve, reject });
    child.stdio[3].write(JSON.stringify({ id, method, params: params || {}, sessionId }) + '\0');
  });
  // Chrome's helper processes can still be writing as it exits, so removal is retried.
  const close = async () => {
    const gone = new Promise((done) => child.on('exit', done));
    send('Browser.close').catch(() => {});
    const timer = setTimeout(() => child.kill(), 5000);
    await gone;
    clearTimeout(timer);
    for (let i = 0; i < 20; i++) {
      try {
        fs.rmSync(profile, { recursive: true, force: true });
        return;
      } catch (e) {
        await sleep(200);
      }
    }
    console.error('left behind: ' + profile);
  };
  return { send, listeners, close };
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function main() {
  const server = await serve();
  const chrome = browser();
  const url = 'http://127.0.0.1:' + server.address().port + '/';
  const errors = [];
  try {
    const { targetId } = await chrome.send('Target.createTarget', { url: 'about:blank' });
    const { sessionId } = await chrome.send('Target.attachToTarget', { targetId, flatten: true });
    const cdp = (method, params) => chrome.send(method, params, sessionId);
    chrome.listeners.push((m) => {
      if (m.method === 'Runtime.exceptionThrown') errors.push(m.params.exceptionDetails.exception.description);
      if (m.method === 'Runtime.consoleAPICalled' && m.params.type === 'error') {
        errors.push(m.params.args.map((a) => a.value || a.description).join(' '));
      }
    });
    await cdp('Page.enable');
    await cdp('Runtime.enable');
    await cdp('Page.bringToFront');

    const js = async (expression) => {
      const r = await cdp('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
      if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception.description + ' in ' + expression);
      return r.result.value;
    };
    const until = async (expression, what) => {
      const end = Date.now() + 60000;
      while (Date.now() < end) {
        if (await js(expression)) return;
        await sleep(50);
      }
      throw new Error('never happened: ' + (what || expression));
    };
    const q = (selector) => 'document.querySelector(' + JSON.stringify(selector) + ')';
    const has = (selector) => js('!!' + q(selector));
    const text = (selector) => js(q(selector) + '.textContent');
    const size = async (width, height) => cdp('Emulation.setDeviceMetricsOverride',
      { width, height, deviceScaleFactor: 1, mobile: width < 600 });
    // Leaves the page first, so an address that differs only in its hash still loads afresh.
    const load = async (hash) => {
      await cdp('Page.navigate', { url: 'about:blank' });
      await until('location.href === "about:blank"');
      await cdp('Page.navigate', { url: url + (hash || '') });
      await until('location.protocol === "http:" && document.readyState === "complete"'
        + ' && !!document.querySelector("#app h1")', 'page load');
      await js('document.fonts.ready.then(() => true)');
    };
    // A real click at the element's centre, so anything covering it makes the test fail.
    const click = async (selector) => {
      await until('!!' + q(selector), 'element ' + selector);
      // A tap this soon after a new question is ignored on purpose.
      if (selector.startsWith('[data-option')) await sleep(350);
      const at = await js('(() => { const el = ' + q(selector) + '; el.scrollIntoView({block: "center"});'
        + ' const r = el.getBoundingClientRect(); const x = r.x + r.width / 2; const y = r.y + r.height / 2;'
        + ' const hit = document.elementFromPoint(x, y); return { x, y, ok: el.contains(hit) }; })()');
      assert.ok(at.ok, selector + ' is covered');
      for (const type of ['mousePressed', 'mouseReleased']) {
        await cdp('Input.dispatchMouseEvent', { type, x: at.x, y: at.y, button: 'left', clickCount: 1 });
      }
      await sleep(30);
    };
    const press = async (key, code, keyCode, textValue) => {
      await cdp('Input.dispatchKeyEvent', { type: 'keyDown', key, code, windowsVirtualKeyCode: keyCode, text: textValue });
      await cdp('Input.dispatchKeyEvent', { type: 'keyUp', key, code, windowsVirtualKeyCode: keyCode });
      await sleep(50);
    };

    // No sideways scroll, and every control is at least 44px (inline card names aside).
    const layout = async (where) => {
      const r = await js('(() => ({ wide: document.documentElement.scrollWidth, view: innerWidth,'
        + ' small: [...document.querySelectorAll("button, select")].filter((b) => !b.classList.contains("namelink")'
        + ' && b.offsetParent).filter((b) => { const s = b.getBoundingClientRect(); return s.height < 43.5 || s.width < 43.5; })'
        + '.map((b) => b.className + ": " + b.textContent),'
        + ' clipped: [...document.querySelectorAll("#app *, dialog[open] *")].filter((e) => e.offsetParent'
        + ' && !e.closest("svg") && e.getBoundingClientRect().right > innerWidth + 0.5).map((e) => e.className) }))()');
      assert.ok(r.wide <= r.view, where + ': scrolls sideways (' + r.wide + ' > ' + r.view + ')');
      assert.deepEqual(r.small, [], where + ': small targets');
      assert.deepEqual(r.clipped, [], where + ': runs off the screen');
    };
    const shot = async (name) => {
      if (!SHOTS) return;
      const { data } = await cdp('Page.captureScreenshot', { format: 'png' });
      fs.writeFileSync(path.join(SHOTS, name + '.png'), Buffer.from(data, 'base64'));
    };
    const stored = (key) => js('JSON.parse(localStorage.getItem(' + JSON.stringify(key || KEY) + '))');
    const store = (key, value) => js('localStorage.setItem(' + JSON.stringify(key) + ', ' + JSON.stringify(value) + ')');
    const current = async () => { const s = (await stored()).session; return s.queue[s.pos].id; };
    // The option that is right (or wrong) for the current question.
    const pick = async (right, deck, key) => {
      const s = (await stored(key)).session;
      const id = s.queue[s.pos].id;
      const value = await js('(async () => { const d = await (await fetch("decks/' + (deck || DECK.key)
        + '.json")).json();'
        + ' const by = (want) => ' + JSON.stringify(s.options) + '.find((o) => want.includes(TrainerCore.grade(d, '
        + JSON.stringify(id) + ', o)));'
        // An unsettled question has no wrong option, only a different one.
        + ' return ' + (right ? 'by(["right", "ok"])' : 'by(["wrong"]) || by(["open"])') + '; })()');
      return '[data-option=' + JSON.stringify(value) + ']';
    };
    const notes = () => js('!!document.querySelector("dialog[open] .notes")');
    // Opens a card, says whether its job notes are there, and closes it again.
    const peek = async (selector) => {
      await click(selector);
      assert.equal(await js(q('#card') + '.open'), true);
      const shown = await notes();
      await press('Escape', 'Escape', 27);
      assert.equal(await js(q('#card') + '.open'), false, 'Escape closes');
      return shown;
    };

    for (const [width, height] of [[360, 740], [720, 900]]) {
      for (const theme of ['light', 'dark']) {
        const tag = width + '-' + theme;
        await size(width, height);
        await cdp('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: theme }] });
        await load();
        await js('localStorage.clear()');
        await load();
        await layout('home ' + tag);
        await shot('home-' + tag);

        // Drill 1: a miss, the map, back, reload, then on to the next question.
        await click('#practise-job');
        await layout('job question ' + tag);
        await shot('job-ask-' + tag);
        assert.equal(await js(q('#nav-map') + '.hidden'), true, 'no map while the question is open');
        const first = await current();
        await click(await pick(false));
        assert.match(await text('#verdict h2'), /Not that one/);
        await layout('job answer ' + tag);
        await shot('job-miss-' + tag);
        await click('#see-map');
        await layout('map from a miss ' + tag);
        assert.equal(await has('.strip.hl'), true, 'the missed card is marked on the map');
        await shot('map-miss-' + tag);
        await click('#back');
        assert.equal(await current(), first);
        assert.match(await text('#verdict h2'), /Not that one/);
        await load();
        assert.equal(await current(), first, 'reload keeps the question');
        assert.equal(await has('#verdict'), true, 'reload keeps the answer');
        await click('#next');
        assert.notEqual(await current(), first);
        assert.equal(await has('#verdict'), false);
        const second = await current();
        const order = await js('[...document.querySelectorAll("[data-option]")].map((e) => e.dataset.option)');
        await load();
        assert.equal(await current(), second, 'reload keeps an unanswered question');
        assert.deepEqual(await js('[...document.querySelectorAll("[data-option]")].map((e) => e.dataset.option)'), order);

        // Keyboard: a number picks, Tab reaches Next, Enter moves on.
        await press('1', 'Digit1', 49, '1');
        assert.equal(await has('#verdict'), true, 'the 1 key answers');
        for (let i = 0; i < 60 && await js('document.activeElement.id') !== 'next'; i++) await press('Tab', 'Tab', 9);
        assert.equal(await js('document.activeElement.id'), 'next', 'Tab reaches Next');
        assert.notEqual(await js('getComputedStyle(document.activeElement).outlineStyle'), 'none', 'visible focus');
        await press('Enter', 'Enter', 13, '\r');
        assert.equal(await has('#verdict'), false, 'Enter moves on');

        // Finish the session: the missed card returns and the count stays at 10.
        let retries = 0;
        for (let i = 0; i < 30 && !await has('#again'); i++) {
          if ((await text('.where p')).startsWith('Again')) retries += 1;
          await click(await pick(true));
          await click('#next');
        }
        assert.ok(retries >= 1, 'the miss came back');
        assert.match(await text('#app h1'), /of \d+ right first time/);
        await layout('summary ' + tag);
        await shot('summary-' + tag);

        // Drill 2, written hand: a card shows its face only until the call is made.
        await click('#nav-home');
        await click('#practise-hand');
        await layout('hand ' + tag);
        await shot('hand-ask-' + tag);
        assert.equal(await peek('.strip'), false, 'no job notes before the answer');
        assert.equal(await js('document.activeElement.classList.contains("strip")'), true, 'focus returns');
        await click(await pick(true));
        assert.match(await text('#verdict h2'), /Right|Suggested/);
        await layout('hand answer ' + tag);
        await shot('hand-answer-' + tag);
        await click('.strip');
        assert.equal(await notes(), true, 'job notes after the answer');
        await layout('card dialog ' + tag);
        await shot('dialog-' + tag);
        if (await has('dialog .chip')) {
          await click('dialog .chip');
          await layout('partner dialog ' + tag);
        }
        await press('Escape', 'Escape', 27);

        // Random sevens.
        await click('#nav-home');
        await click('#random');
        await layout('random ' + tag);
        assert.equal(await peek('.strip'), false, 'no job notes before the call');
        assert.equal(await js(q('#nav-map') + '.hidden'), true);
        await click('[data-option="keep"]');
        assert.match(await text('#verdict h2'), /rule of thumb/i);
        await layout('random answer ' + tag);
        await shot('random-' + tag);
        assert.equal(await peek('.strip'), true);
        const hand = (await stored()).random.hand;
        await load();
        assert.deepEqual((await stored()).random.hand, hand, 'reload keeps the random hand');

        // Drill 3.
        await click('#nav-home');
        await click('#practise-third');
        await layout('third ' + tag);
        await shot('third-ask-' + tag);
        if (await has('.read')) assert.equal(await peek('.read'), false, '"Read" shows the card only');
        await click(await pick(false));
        await layout('third answer ' + tag);
        await shot('third-miss-' + tag);
        if (await has('.read')) assert.equal(await peek('.read'), true, 'and everything after the answer');
        if (await has('#see-map')) {
          const asked = await current();
          await click('#see-map');
          await click('#back');
          assert.equal(await current(), asked);
        }

        // Engine map from the start page.
        await click('#nav-home');
        await click('#to-map');
        await layout('map ' + tag);
        await shot('map-' + tag);
        assert.equal(await has('#back'), false);
        assert.deepEqual(await js('[...document.querySelectorAll(".plan .job")].map((e) => e.id.slice(4))'),
          DECK.steps.flatMap((s) => s.jobs), 'every job is on the plan, step by step');
        for (const job of DECK.jobs) {
          await click('#job-' + job.id);
          assert.equal(await text('h1'), job.name);
          assert.match(await text('.step-line'), new RegExp(DECK.steps.find((s) => s.jobs.includes(job.id)).name));
          const reasons = [...DECK.jobs.filter((j) => job.id in j.feeds).map((j) => j.feeds[job.id]),
            ...Object.values(job.feeds)];
          assert.equal(await js('document.querySelectorAll(".links li p").length'), reasons.length, job.id + ': links');
          await layout('map job ' + job.id + ' ' + tag);
          if (job === DECK.jobs[2]) await shot('map-job-' + tag);
          await click('#plan');
          assert.equal(await js('document.activeElement.id'), 'job-' + job.id, 'back on the job it came from');
        }
        await click('#job-' + DECK.jobs[0].id);
        const linked = await text('.links .job');
        await click('.links .job');
        assert.equal(await text('h1'), linked, 'a link opens the other job');
        await click('#nav-map');
        assert.equal(await has('.plan'), true, 'the header link shows the plan');
      }
    }

    await size(360, 740);
    const fresh = async (hash) => {
      await load();
      await js('localStorage.clear()');
      await load(hash);
    };

    // A double tap on Next must not answer the question it brings up.
    await fresh();
    await click('#start');
    await click(await pick(true));
    await until('!!' + q('#next'));
    const tapped = await js('(() => { document.querySelector("#next").click();'
      + ' document.querySelector("[data-option]").dispatchEvent(new MouseEvent("click", { bubbles: true, detail: 2 }));'
      + ' return !!document.querySelector("#verdict"); })()');
    assert.equal(tapped, false, 'the second tap was ignored');
    await click('[data-option]');
    assert.equal(await has('#verdict'), true, 'a later tap answers');

    // The drill session and the random hand are both kept.
    const asked = await current();
    await click('#nav-home');
    await click('#random');
    const dealt = (await stored()).random.hand;
    await click('#nav-home');
    assert.equal(await has('#resume'), true);
    assert.equal(await has('#resume-random'), true);
    await layout('two resume buttons');
    await click('#resume');
    assert.equal(await current(), asked);
    assert.equal(await has('#verdict'), true);
    await click('#nav-home');
    await click('#resume-random');
    assert.deepEqual((await stored()).random.hand, dealt);
    assert.equal(await js('document.querySelectorAll(".strip").length'), 7);

    // Damaged saved data does not lock the page.
    const good = Object.assign(await stored(), { showing: 'session' });
    for (const [what, damaged] of [
      ['log of null', Object.assign({}, good, { inSession: true, session: Object.assign({}, good.session, { log: [null] }) })],
      ['unknown id in a finished log', Object.assign({}, good, { inSession: true, session: Object.assign(
        {}, good.session, { done: true, log: [{ id: 'job:Gone', outcome: 'right', retry: false }] }) })],
    ]) {
      await store(KEY, JSON.stringify(damaged));
      await load();
      assert.equal(await has('#start'), true, what + ': the start page');
      assert.equal(await has('#resume'), false, what);
      assert.equal(await has('#reset'), true, what);
    }
    await store(KEY, '{not json');
    await load();
    assert.equal(/not saving/.test(await text('.reset')), false, 'bad text is not a storage failure');
    await store(KEY, JSON.stringify({ v: 1, items: [], session: null, inSession: false }));
    await load();
    await click('#start');
    await click('[data-option]');
    assert.equal(Object.keys((await stored()).items).length, 1, 'answers are saved over a damaged item list');
    await store(KEY, JSON.stringify({ v: 1, items: { ['job:' + DECK.cards[0].name]: {} }, inSession: false }));
    await load();
    assert.match(await text('.stats'), /Seen 0 of/, 'a damaged record is asked again');

    // Two tabs: each answer is kept.
    await fresh();
    const other = await chrome.send('Target.createTarget', { url: 'about:blank' });
    const attached = await chrome.send('Target.attachToTarget', { targetId: other.targetId, flatten: true });
    const second = async (expression) => (await chrome.send('Runtime.evaluate',
      { expression, returnByValue: true, awaitPromise: true }, attached.sessionId)).result.value;
    await chrome.send('Page.navigate', { url }, attached.sessionId);
    for (let i = 0; i < 1200 && !await second('!!document.querySelector("#start")'); i++) await sleep(50);
    await click('#practise-hand');
    await second('document.querySelector("#practise-third").click()');
    await click('[data-option="keep"]');
    await sleep(500);
    await second('new Promise((r) => setTimeout(() => { document.querySelector("[data-option]")'
      + '.dispatchEvent(new MouseEvent("click", { bubbles: true })); r(true); }, 400))');
    const saved = Object.keys((await stored()).items).map((id) => id.split(':')[0]).sort();
    assert.deepEqual(saved, ['hand', 'third'], 'one answer from each tab');
    await chrome.send('Target.closeTarget', { targetId: other.targetId });
    await cdp('Page.bringToFront');

    // The deck picker.
    assert.equal(await has('#deck'), false, 'one deck: no picker');
    served.two = true;
    const deckFiles = () => served.requests.filter((r) => /^\/decks\/(?!index)/.test(r));
    const choose = async (key, name) => {
      await js('(() => { const s = document.querySelector("#deck"); s.value = ' + JSON.stringify(key)
        + '; s.dispatchEvent(new Event("change")); })()');
      await until('document.querySelector("#app h1") && document.querySelector("#app h1").textContent === '
        + JSON.stringify(name));
    };
    await fresh();
    assert.equal(await js('document.querySelectorAll("#deck option").length'), 2);
    assert.equal(await text('#app h1'), DECK.name);
    await layout('picker');
    await shot('picker-360');
    await click('#practise-job');
    await click(await pick(true));
    await click('#nav-home');
    served.requests.length = 0;
    await choose(SECOND.key, SECOND.name);
    assert.deepEqual(deckFiles(), ['/decks/test_partners.json'], 'only the chosen file is loaded');
    assert.equal(await js('location.hash'), '#test-partners');
    assert.match(await text('.stats'), /Seen 0 of/, 'progress is per deck');
    assert.equal(await text('.commander'), 'Commanders: Test Commander and Test Piece A');
    assert.deepEqual(await js('[...document.querySelectorAll(".commander button.namelink")].map((b) => b.textContent)'),
      ['Test Commander', 'Test Piece A']);
    await layout('partner deck');
    await click('.commander button.namelink:last-of-type');
    assert.equal(await text('#card-title'), 'Test Piece A');
    await press('Escape', 'Escape', 27);
    await click('#practise-third');
    await click(await pick(true, SECOND.key, SECOND_KEY));
    assert.equal(Object.keys((await stored()).items).length, 1, 'the first deck is untouched');
    assert.equal(Object.keys((await stored(SECOND_KEY)).items).length, 1);
    served.requests.length = 0;
    await load();
    assert.equal(await has('#verdict'), true, 'the last deck is remembered, with its question');
    assert.deepEqual(deckFiles().filter((r) => !r.includes(DECK.key)), deckFiles());
    await click('#nav-home');
    assert.equal(await text('#app h1'), SECOND.name);
    await choose(DECK.key, DECK.name);
    assert.match(await text('.stats'), /Seen 1 of/);
    await load('#test-partners');
    assert.equal(await js('!!document.querySelector("#verdict") || document.querySelector("#app h1").textContent === '
      + JSON.stringify(SECOND.name)), true, 'the address opens that deck');
    assert.equal(await stored('piloting-trainer:last-deck'), SECOND.key);
    await load('#no-such-deck');
    assert.equal(await stored('piloting-trainer:last-deck'), SECOND.key, 'an unknown address is passed over');
    await js('location.hash = "#" + ' + JSON.stringify(DECK.key.replace(/_/g, '-')));
    await until('document.querySelector("#app h1")?.textContent === ' + JSON.stringify(DECK.name), 'hash change');

    // A third-drill item with a situation shows it above the board.
    const item = SECOND.third.items.find((t) => t.situation);
    await store(SECOND_KEY, JSON.stringify({ v: 1, items: {}, inSession: true, showing: 'session', session: {
      mode: 'session', drill: 'third', queue: [{ id: 'third:' + item.id, retry: false }], pos: 0,
      options: item.options, answer: null, log: [], done: false } }));
    await load('#test-partners');
    assert.equal(await text('.situation'), item.situation);
    assert.equal(await js('!!(' + q('.situation') + '.compareDocumentPosition(' + q('.area')
      + ') & Node.DOCUMENT_POSITION_FOLLOWING)'), true, 'above the board');
    await layout('situation');
    await shot('situation-360');
    served.two = false;

    // A deck file that loads but cannot be used is told apart from one that does not load.
    served.broken = true;
    await fresh();
    assert.match(await text('#app h1'), /didn\u2019t start/);
    assert.equal(await has('#clear'), true);
    served.broken = false;

    // data-theme on the root wins over the system setting.
    await size(360, 740);
    for (const [system, forced] of [['dark', 'light'], ['light', 'dark']]) {
      await cdp('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: system }] });
      await load();
      await js('localStorage.clear()');
      await load();
      const before = await js('getComputedStyle(document.body).backgroundColor');
      await js('document.documentElement.dataset.theme = ' + JSON.stringify(forced));
      assert.notEqual(await js('getComputedStyle(document.body).backgroundColor'), before, 'data-theme ' + forced);
    }

    // Card pictures: in the question, the hand, the lists and the card dialog.
    const loaded = (selector) => until('[...document.querySelectorAll(' + JSON.stringify(selector)
      + ')].length > 0 && [...document.querySelectorAll(' + JSON.stringify(selector)
      + ')].every((i) => i.complete && i.naturalWidth)', 'pictures in ' + selector);
    for (const width of [360, 900]) {
      await size(width, 800);
      served.pictures = 'all';
      await fresh();
      await click('#practise-job');
      await loaded('.face img');
      await layout('picture question ' + width);
      await shot('picture-job-' + width);
      assert.equal(await js(q('.face-fold') + '.open'), false, 'the text is folded away');
      assert.equal(await peek('button.face-pics'), false, 'a tap shows the card, not its notes');
      await click('.face-fold summary');
      assert.equal(await js(q('.face-fold') + '.open'), true, 'and one tap from view');
      await click('#nav-home');
      await click('#practise-hand');
      await loaded('.pics .strip img');
      assert.equal(await js('document.querySelectorAll(".pics .strip img").length'), 7);
      await layout('picture hand ' + width);
      await shot('picture-hand-' + width);
      await click('.pics .strip');
      await loaded('dialog .face img');
      await layout('picture dialog ' + width);
      await press('Escape', 'Escape', 27);
      await click('#nav-home');
      await click('#to-map');
      await click('#job-' + DECK.cards[0].job);
      await layout('picture map ' + width);
      await shot('picture-map-' + width);
      const two = DECK.cards[0].name;
      await click('[data-card=' + JSON.stringify(two) + ']');
      assert.equal(await js('document.querySelectorAll("dialog .face img").length'), 2, 'both sides in the dialog');
      await press('Escape', 'Escape', 27);

      // Pictures that do not load give way to the text.
      served.pictures = 'lost';
      await js('localStorage.clear()');
      await load();
      await click('#practise-job');
      await until('!document.querySelector(".face img") && document.querySelector(".face-fold").open', 'the text opens');
      assert.equal(await has('.face-pics'), false);
      await layout('lost pictures ' + width);
      await click('#nav-home');
      await click('#practise-hand');
      await until('!document.querySelector(".strip img") && !document.querySelector(".has-art")', 'plain title bars');
      await layout('lost hand ' + width);
    }
    served.pictures = 'late';
    await fresh();
    await click('#practise-job');
    assert.equal(await has('.face'), true, 'a deck does not wait for ever for its pictures');
    served.pictures = null;
    await size(360, 740);
    await fresh();

    // Reset asks first, on the page.
    await load();
    await click('#start');
    await click(await pick(true));
    await click('#nav-home');
    assert.equal(await has('#resume'), true);
    await click('#reset');
    await shot('reset-360');
    await click('#reset-no');
    assert.ok(Object.keys((await stored()).items).length > 0);
    await click('#reset');
    await click('#reset-yes');
    assert.deepEqual((await stored()).items, {});
    assert.equal(await has('#resume'), false);

    // Storage that throws: the page still works and says so.
    await cdp('Page.addScriptToEvaluateOnNewDocument', {
      source: 'Object.defineProperty(window, "localStorage", { get() { throw new Error("blocked"); } });',
    });
    await load();
    assert.match(await text('.reset'), /not saving progress/);
    await click('#start');
    await click('[data-option]');
    assert.equal(await has('#verdict'), true);
    await click('#next');

    assert.deepEqual(errors, [], 'page errors');
    console.log('browser smoke: ok (' + (useFixture ? 'fixture' : 'shipped') + ' deck)');
  } finally {
    await chrome.close();
    server.close();
  }
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
