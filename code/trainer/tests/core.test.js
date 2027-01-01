// node --test code/trainer/tests/core.test.js
'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const Core = require(path.join(__dirname, '..', 'core.js'));
const fixture = require('./fixture_deck.json');

const deck = () => structuredClone(fixture);

// Small seeded generator (mulberry32), so failures repeat.
function seeded(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6D2B79F5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const TODAY = '2026-06-10';

test('dates are local calendar days and cross month, year and clock changes', () => {
  assert.equal(Core.localDate(new Date(2026, 0, 1, 0, 5)), '2026-01-01');
  assert.equal(Core.localDate(new Date(2026, 11, 31, 23, 55)), '2026-12-31');
  assert.equal(Core.addDays('2026-12-31', 1), '2027-01-01');
  assert.equal(Core.addDays('2028-02-28', 1), '2028-02-29');
  assert.equal(Core.addDays('2026-03-07', 3), '2026-03-10');
  assert.equal(Core.addDays('2026-10-31', 16), '2026-11-16');
});

test('the library is the 99: qty respected, commander left out', () => {
  const lib = Core.library(deck());
  assert.equal(lib.length, 99);
  assert.equal(lib.filter((n) => n === 'Test Island').length, 69);
  assert.ok(!lib.includes('Test Commander'));
});

test('partner commanders are both left out', () => {
  const d = deck();
  d.commander = 'Test Commander + Test Rock';
  assert.deepEqual(Core.commanderNames(d).sort(), ['Test Commander', 'Test Rock']);
  assert.equal(Core.library(d).length, 98);
});

test('hands are dealt without replacement', () => {
  const d = deck();
  const lib = Core.library(d);
  const rng = seeded(1);
  for (let i = 0; i < 500; i++) {
    const hand = Core.dealHand(lib, rng);
    assert.equal(hand.length, 7);
    const count = {};
    for (const n of hand) count[n] = (count[n] || 0) + 1;
    for (const [n, c] of Object.entries(count)) assert.ok(c <= d.cards.find((x) => x.name === n).qty, n);
  }
  assert.equal(lib.length, 99, 'the library is not consumed');
  assert.deepEqual(Core.dealHand(['a', 'b', 'c'], rng).sort(), ['a', 'b', 'c']);
});

test('every card in the library gets dealt', () => {
  const lib = Core.library(deck());
  const rng = seeded(2);
  const seen = new Set();
  for (let i = 0; i < 2000; i++) Core.dealHand(lib, rng).forEach((n) => seen.add(n));
  assert.equal(seen.size, new Set(lib).size);
});

const I = 'Test Island';
const W = 'Test Wastes';
const R = 'Test Rock';
const T = 'Test Tutor';
const C = 'Test Counter';
const G = 'Test Giant';
const judge = (...cards) => Core.judgeHand(deck(), cards);

test('rule of thumb: keep with blue, rock and a tutor or an engine', () => {
  assert.equal(judge(I, W, R, T, G, C, C).verdict, 'keep');
  assert.equal(judge(I, W, R, 'Test Engine', G, C, C).verdict, 'keep');
  assert.equal(judge(I, W, R, C, C, G, G).verdict, 'open');
  assert.equal(judge(I, W, T, C, C, G, G).verdict, 'open');
});

test('rule of thumb: keep with a combo piece, its tutor and a blue source', () => {
  const j = judge(I, W, 'Test Piece A', T, G, C, C);
  assert.equal(j.verdict, 'keep');
  assert.deepEqual(j.keepReasons, ['pair']);
  assert.equal(judge(I, W, 'Test Piece B', T, G, C, C).verdict, 'open');
});

test('rule of thumb: no lands, or more than the most, ships', () => {
  assert.deepEqual(judge(R, R, R, T, C, G, G).shipReasons[0], 'no-lands');
  assert.equal(judge(I, I, I, I, I, R, T).verdict, 'keep', 'five lands are fine');
  const six = judge(I, I, I, I, I, I, T);
  assert.equal(six.verdict, 'ship');
  assert.equal(six.shipReasons[0], 'many-lands');
  assert.equal(judge(I, I, I, I, I, I, I).shipReasons[0], 'many-lands');
});

test('rule of thumb: one land needs the rocks', () => {
  const one = judge(I, R, T, C, C, G, G);
  assert.equal(one.verdict, 'ship');
  assert.equal(one.shipReasons[0], 'few-lands');
  assert.equal(judge(I, R, R, T, C, G, G).verdict, 'keep', 'two rocks make up for it');
});

test('rule of thumb: no blue source ships, unless a whole excused group is in hand', () => {
  const noBlue = judge(W, W, R, T, C, C, G);
  assert.equal(noBlue.verdict, 'ship');
  assert.deepEqual(noBlue.shipReasons, ['no-blue']);
  const excused = judge(W, W, R, T, C, 'Test Seven', G);
  assert.equal(excused.verdict, 'open', 'excused, but the keep rules still want blue');
  assert.deepEqual(excused.shipReasons, []);
  const d = deck();
  d.checklist.no_blue_ok = [[W, 'Test Seven'], []];
  assert.equal(Core.judgeHand(d, [W, W, R, T, C, C, G]).verdict, 'ship', 'half a group, or an empty one, is no excuse');
});

test('rule of thumb: only seven-drops ships, and ship beats a matching keep', () => {
  const big = judge(I, I, I, I, G, 'Test Seven', 'Test Commander');
  assert.equal(big.verdict, 'ship');
  assert.deepEqual(big.shipReasons, ['all-expensive']);
  const d = deck();
  d.checklist.rock = [G];
  d.checklist.engine = ['Test Seven'];
  assert.equal(Core.judgeHand(d, [I, I, I, I, I, G, 'Test Seven']).verdict, 'ship');
});

test('rule of thumb without "lands": only all lands ships on land count', () => {
  const d = deck();
  delete d.checklist.lands;
  delete d.checklist.no_blue_ok;
  const verdict = (...cards) => Core.judgeHand(d, cards);
  assert.equal(verdict(I, R, T, C, C, G, G).verdict, 'keep');
  assert.equal(verdict(I, I, I, I, I, I, T).verdict, 'open');
  assert.equal(verdict(R, R, R, T, C, G, G).shipReasons[0], 'no-blue');
  assert.deepEqual(verdict(I, I, I, I, I, I, I).shipReasons, ['all-lands']);
});

test('rule of thumb reports the land count and what it found', () => {
  const j = judge(I, I, W, R, 'Test Piece B', G, 'Test Seven');
  assert.equal(j.lands, 3);
  assert.deepEqual(j.checks.rock, [R]);
  assert.deepEqual(j.checks.combo, ['Test Piece B']);
});

test('job options: the right one, three others, never an "also" job', () => {
  const d = deck();
  const rng = seeded(3);
  for (const card of d.cards) {
    for (let i = 0; i < 50; i++) {
      const options = Core.jobOptions(d, card, rng);
      assert.equal(options.length, 4);
      assert.equal(new Set(options).size, 4);
      assert.ok(options.includes(card.job));
      for (const also of card.also) assert.ok(!options.includes(also), card.name + ' offered ' + also);
    }
  }
});

test('grading', () => {
  const d = deck();
  assert.equal(Core.grade(d, 'job:Test Rock', 'mana'), 'right');
  assert.equal(Core.grade(d, 'job:Test Rock', 'beat'), 'wrong');
  assert.equal(Core.grade(d, 'hand:h1', 'keep'), 'right');
  assert.equal(Core.grade(d, 'hand:h1', 'ship'), 'wrong');
  assert.equal(Core.grade(d, 'hand:h3', 'ship'), 'open');
  assert.equal(Core.grade(d, 'third:t1', 'Test Piece B'), 'right');
  assert.equal(Core.grade(d, 'third:t1', 'Test Finisher'), 'ok');
  assert.equal(Core.grade(d, 'third:t1', 'Test Rock'), 'wrong');
  assert.equal(Core.grade(d, 'third:t2', 'Pass the turn'), 'open');
});

test('Leitner boxes: up by 1, 3, 7, 16 days, a miss back to box 0', () => {
  let rec;
  let day = TODAY;
  const gaps = [1, 3, 7, 16, 16];
  const boxes = [1, 2, 3, 4, 4];
  gaps.forEach((gap, i) => {
    rec = Core.schedule(rec, 'right', day);
    assert.equal(rec.box, boxes[i]);
    assert.equal(rec.due, Core.addDays(day, gap));
    day = rec.due;
  });
  rec = Core.schedule(rec, 'wrong', day);
  assert.equal(rec.box, 0);
  assert.equal(rec.due, day);
  assert.equal(rec.missed, 1);
  assert.equal(Core.schedule(rec, 'ok', day).box, 1);
});

test('a correct answer before the due day does not move a card up', () => {
  const rec = Core.schedule(undefined, 'right', TODAY);
  const again = Core.schedule(rec, 'right', TODAY);
  assert.equal(again.box, 1);
  assert.equal(again.due, rec.due);
  assert.equal(again.seen, 2);
  assert.equal(rec.seen, 1, 'the old record is not changed');
});

test('an unsettled answer is not a miss', () => {
  const rec = Core.schedule(undefined, 'open', TODAY);
  assert.equal(rec.missed, 0);
  assert.equal(rec.due, Core.addDays(TODAY, 1));
});

test('a session takes due items first, then new ones, then those due soonest', () => {
  const d = deck();
  const items = Core.listItems(d);
  const records = {};
  const due = items.slice(0, 3).map((i) => i.id);
  due.forEach((id) => { records[id] = { box: 1, due: '2026-06-01', seen: 1, missed: 0 }; });
  const later = items.slice(3, 6).map((i) => i.id);
  later.forEach((id, n) => { records[id] = { box: 2, due: '2026-07-0' + (n + 1), seen: 1, missed: 0 }; });
  for (let seed = 0; seed < 20; seed++) {
    const ids = Core.buildSession(items, records, TODAY, 10, seeded(seed));
    assert.equal(ids.length, 10);
    assert.equal(new Set(ids).size, 10, 'no repeats');
    assert.deepEqual(ids.slice(0, 3).sort(), due.slice().sort());
    for (const id of ids.slice(3)) assert.ok(!records[id], 'then new items: ' + id);
  }
  const all = Core.buildSession(items, records, TODAY, 1000, seeded(9));
  assert.equal(all.length, items.length);
  assert.deepEqual(all.slice(-3), later);
});

test('a mixed session draws on every drill', () => {
  const d = deck();
  for (let seed = 0; seed < 30; seed++) {
    const s = Core.startSession(d, {}, 'mix', TODAY, seeded(seed));
    const drills = new Set(s.queue.map((e) => e.id.split(':')[0]));
    assert.deepEqual([...drills].sort(), ['hand', 'job', 'third']);
  }
});

test('a single drill session stays in its drill; quiz false is never asked', () => {
  const d = deck();
  for (const drill of Core.DRILLS) {
    const s = Core.startSession(d, {}, drill, TODAY, seeded(4));
    assert.ok(s.queue.every((e) => e.id.startsWith(drill + ':')));
  }
  assert.ok(!Core.listItems(d).some((i) => i.id === 'job:Test Island'));
  d.hands = [];
  assert.equal(Core.startSession(d, {}, 'hand', TODAY, seeded(4)), null);
});

// Answers the current question correctly or not.
function choiceFor(d, s, right) {
  const id = s.queue[s.pos].id;
  return s.options.find((o) => (Core.grade(d, id, o) === 'wrong') !== right);
}

test('a miss comes back three questions later, in box 0, as an extra', () => {
  const d = deck();
  const rng = seeded(5);
  const records = {};
  const s = Core.startSession(d, records, 'job', TODAY, rng);
  assert.equal(s.queue.length, 10);
  const id = s.queue[0].id;
  Core.submit(d, s, records, choiceFor(d, s, false), TODAY);
  assert.equal(records[id].box, 0);
  assert.deepEqual(s.queue[4], { id, retry: true });
  assert.deepEqual(Core.position(s), { number: 1, total: 10, retry: false });
  let asked = 1;
  while (Core.advance(d, s, rng)) {
    asked += 1;
    Core.submit(d, s, records, choiceFor(d, s, true), TODAY);
  }
  assert.equal(asked, 11);
  assert.equal(s.done, true);
  assert.equal(records[id].box, 1, 'right on the retry moves it up');
  assert.equal(records[id].due, Core.addDays(TODAY, 1));
});

test('a miss near the end comes back at the end, and again while missed', () => {
  const d = deck();
  const rng = seeded(6);
  const records = {};
  const s = Core.startSession(d, records, 'job', TODAY, rng);
  s.pos = 9;
  s.options = Core.jobOptions(d, d.cards.find((c) => 'job:' + c.name === s.queue[9].id), rng);
  Core.submit(d, s, records, choiceFor(d, s, false), TODAY);
  assert.equal(s.queue.length, 11);
  assert.ok(Core.advance(d, s, rng));
  assert.deepEqual(Core.position(s), { number: 10, total: 10, retry: true });
  Core.submit(d, s, records, choiceFor(d, s, false), TODAY);
  assert.equal(s.queue.length, 12);
});

test('a question is graded once', () => {
  const d = deck();
  const records = {};
  const s = Core.startSession(d, records, 'job', TODAY, seeded(7));
  const wrong = choiceFor(d, s, false);
  Core.submit(d, s, records, wrong, TODAY);
  Core.submit(d, s, records, choiceFor(d, s, true), TODAY);
  assert.equal(s.answer.choice, wrong);
  assert.equal(s.log.length, 1);
  assert.equal(s.queue.length, 11);
  const fresh = Core.startSession(d, records, 'job', TODAY, seeded(8));
  assert.equal(Core.submit(d, fresh, records, 'not-an-option', TODAY), null);
});

test('a stored session resumes; one from a changed deck does not', () => {
  const d = deck();
  const records = {};
  const rng = seeded(10);
  const s = Core.startSession(d, records, 'mix', TODAY, rng);
  const stored = JSON.parse(JSON.stringify(s));
  assert.deepEqual(Core.restore(d, stored, rng), s);

  Core.submit(d, s, records, choiceFor(d, s, false), TODAY);
  assert.deepEqual(Core.restore(d, JSON.parse(JSON.stringify(s)), rng).answer, s.answer);

  const gone = JSON.parse(JSON.stringify(s));
  gone.queue[2].id = 'job:Cut Card';
  assert.equal(Core.restore(d, gone, rng), null);
  assert.equal(Core.restore(d, { mode: 'session' }, rng), null);
  assert.equal(Core.restore(d, null, rng), null);

  const random = Core.startRandom(d, rng);
  assert.equal(Core.restore(d, JSON.parse(JSON.stringify(random)), rng).hand.length, 7);
  assert.equal(Core.restore(d, { mode: 'random', hand: ['Cut Card'] }, rng), null);
});

test('stored options that no longer fit the deck are redrawn', () => {
  const d = deck();
  const rng = seeded(11);
  const s = Core.startSession(d, {}, 'third', TODAY, rng);
  s.options = ['stale'];
  const back = Core.restore(d, s, rng);
  const item = Core.findItem(d, back.queue[0].id);
  assert.deepEqual(back.options.slice().sort(), item.data.options.slice().sort());
  assert.equal(back.answer, null);
});

test('progress counts per drill', () => {
  const d = deck();
  const records = {
    'job:Test Rock': { box: 3, due: '2026-07-01' },
    'job:Test Tutor': { box: 0, due: TODAY },
    'hand:h1': { box: 1, due: '2026-06-09' },
    'job:Cut Card': { box: 4, due: '2026-07-01' },
  };
  const p = Core.progress(d, records, TODAY);
  assert.deepEqual(p.job, { total: 11, seen: 2, due: 1, known: 1 });
  assert.deepEqual(p.hand, { total: 3, seen: 1, due: 1, known: 0 });
  assert.deepEqual(p.third, { total: 2, seen: 0, due: 0, known: 0 });
});

test('text splits into symbols and whole card names, longest first', () => {
  const names = ['Island', 'Urza', "Urza's Saga", 'Karn, Scion of Urza'];
  const tokens = Core.tokenize("{2}{U}: Karn, Scion of Urza and Urza's Saga, not Islands. Island (x+y)", names);
  assert.deepEqual(tokens.filter((t) => t.t === 'name').map((t) => t.v),
    ['Karn, Scion of Urza', "Urza's Saga", 'Island']);
  assert.deepEqual(tokens.filter((t) => t.t === 'sym').map((t) => t.v), ['2', 'U']);
  assert.deepEqual(Core.tokenize('', names), []);
  assert.deepEqual(Core.tokenize('a <b>', []), [{ t: 'text', v: 'a <b>' }]);
});

test('every symbol has words', () => {
  assert.equal(Core.symbolLabel('U'), 'one blue mana');
  assert.equal(Core.symbolLabel('12'), '12 generic mana');
  assert.equal(Core.symbolLabel('T'), 'tap');
  assert.equal(Core.symbolLabel('X'), 'X mana');
  assert.equal(Core.symbolLabel('W/B'), 'white or black mana');
});

test('a keep needs three different cards for blue, the rock and the tutor or engine', () => {
  const d = deck();
  d.checklist.blue = [I, R, T];
  const verdict = (...cards) => Core.judgeHand(d, cards);
  const shared = verdict(W, W, W, R, T, G, C);
  assert.equal(shared.verdict, 'open', 'T is the only blue besides the rock, and the only tutor');
  assert.deepEqual(shared.openReasons, ['shared-card']);
  assert.equal(verdict(I, W, W, R, T, G, C).verdict, 'keep', 'with an Island there are three cards');
  const oneCard = verdict(W, W, W, R, C, G, 'Test Engine');
  assert.equal(oneCard.verdict, 'open');
  assert.deepEqual(oneCard.openReasons, ['shared-card']);
  assert.equal(verdict(I, W, W, R, 'Test Engine', G, C).verdict, 'keep');
  d.checklist.tutor = [R];
  assert.equal(verdict(I, W, W, R, C, G, C).verdict, 'open', 'one card is not both rock and tutor');
  d.checklist.rock = [R, 'Test Engine'];
  assert.equal(verdict(I, W, W, R, 'Test Engine', G, C).verdict, 'keep');
});

test('weak_blue: a hand whose only blue is weak is never a keep', () => {
  const d = deck();
  d.checklist.blue = [I, C];
  const verdict = (...cards) => Core.judgeHand(d, cards);
  assert.equal(verdict(W, W, C, R, T, G, G).verdict, 'keep', 'without the field nothing changes');
  d.checklist.weak_blue = [C];
  const weak = verdict(W, W, C, R, T, G, G);
  assert.equal(weak.verdict, 'open');
  assert.deepEqual(weak.keepReasons, []);
  assert.equal(weak.openReasons[0], 'weak-blue');
  assert.equal(verdict(W, W, C, 'Test Piece A', T, G, G).verdict, 'open', 'a pair is held back too');
  assert.equal(verdict(W, I, C, R, T, G, G).verdict, 'keep', 'a solid source is there as well');
  assert.equal(verdict(W, W, R, T, G, G, G).verdict, 'ship', 'ship is still tested first');
});

test('not_for_one: those rocks do not make up for a missing land', () => {
  const d = deck();
  d.checklist.rock = [R, 'Test Engine'];
  const hand = [I, R, 'Test Engine', T, C, G, G];
  assert.equal(Core.judgeHand(d, hand).verdict, 'keep');
  d.checklist.not_for_one = [R];
  const j = Core.judgeHand(d, hand);
  assert.equal(j.verdict, 'ship');
  assert.equal(j.shipReasons[0], 'few-lands');
  assert.equal(Core.judgeHand(d, [I, W, R, T, C, G, G]).verdict, 'keep', 'with two lands it is still a rock');
});

test('partner commanders joined by "and", in the order written', () => {
  const d = deck();
  d.commander = 'Test Giant and Test Commander';
  assert.deepEqual(Core.commanderNames(d), ['Test Giant', 'Test Commander']);
  assert.equal(Core.library(d).length, 98);
  const names = ['Alms and Ash', 'Bo, the And', 'Ash'];
  const e = { commander: 'Bo, the And and Alms and Ash', cards: names.map((name) => ({ name })) };
  assert.deepEqual(Core.commanderNames(e).slice(0, 2), ['Bo, the And', 'Alms and Ash']);
});

test('damaged item records are dropped and so asked again', () => {
  const good = { box: 2, due: '2026-06-01', seen: 3, missed: 1 };
  const items = Core.cleanRecords({
    a: good, b: {}, c: 'x', d: null, e: { box: 9, due: '2026-06-01' }, f: { box: 1, due: 'soon' },
    g: { box: 1, due: '2026-06-01', seen: 'many' },
  });
  assert.deepEqual(Object.keys(items), ['a', 'g']);
  assert.deepEqual(items.a, good);
  assert.equal(items.g.seen, 0);
  for (const bad of [[], 'x', null, 7]) assert.deepEqual(Core.cleanRecords(bad), {});
});

test('saved state: old and damaged shapes', () => {
  const empty = { v: 1, items: {}, session: null, random: null, showing: 'session', inSession: false };
  for (const bad of [null, 'x', [], { v: 2 }, { v: 1, items: [] }]) assert.deepEqual(Core.cleanState(bad), empty);
  const old = Core.cleanState({ v: 1, items: {}, inSession: true, session: { mode: 'random', hand: ['a'] } });
  assert.equal(old.session, null);
  assert.equal(old.showing, 'random');
  assert.deepEqual(old.random.hand, ['a']);
  const both = Core.cleanState({ v: 1, items: {}, session: { mode: 'session' }, random: { mode: 'random' } });
  assert.equal(both.session.mode, 'session');
  assert.equal(both.random.mode, 'random');
});

test('a damaged stored session is refused, not crashed on', () => {
  const d = deck();
  const rng = seeded(20);
  const records = {};
  const s = Core.startSession(d, records, 'job', TODAY, rng);
  Core.submit(d, s, records, choiceFor(d, s, false), TODAY);
  const copy = () => structuredClone(s);
  assert.ok(Core.restore(d, copy(), rng));
  const damage = [
    (x) => { x.log = [null]; },
    (x) => { x.log = [{ id: 'job:Cut Card', outcome: 'wrong', retry: false }]; },
    (x) => { x.log[0].outcome = 'maybe'; },
    (x) => { x.log = 'x'; },
    (x) => { x.queue = [null]; },
    (x) => { x.queue = 'x'; },
    (x) => { x.pos = 'push'; },
    (x) => { x.pos = 99; },
    (x) => { x.answer = {}; },
    (x) => { delete x.answer; },
    (x) => { x.answer.choice = 'not offered'; },
  ];
  damage.forEach((change, i) => {
    const x = copy();
    change(x);
    assert.equal(Core.restore(d, x, rng), null, 'damage ' + i);
  });
  assert.equal(Core.restore(d, { mode: 'random', hand: [I], answer: {} }, rng), null);
});

test('an answered question whose options were reworded is not asked or counted again', () => {
  const d = deck();
  const rng = seeded(21);
  const records = {};
  const s = Core.startSession(d, records, 'third', TODAY, rng);
  const id = s.queue[0].id;
  Core.submit(d, s, records, choiceFor(d, s, true), TODAY);
  const item = d.third.items.find((t) => 'third:' + t.id === id);
  item.options = item.options.map((o) => (o === item.best ? o : o + ' (reworded)'));
  const back = Core.restore(d, structuredClone(s), rng);
  assert.equal(back.pos, 1, 'passed over');
  assert.equal(back.answer, null);
  assert.equal(back.log.filter((l) => l.id === id).length, 1);
  assert.equal(records[id].seen, 1);

  // On the last question there is nothing to move to, so the session ends.
  Core.submit(d, back, records, choiceFor(d, back, true), TODAY);
  const last = d.third.items.find((t) => 'third:' + t.id === back.queue[back.pos].id);
  last.options = last.options.map((o) => o + '!');
  const ended = Core.restore(d, structuredClone(back), rng);
  assert.equal(ended.done, true);
  assert.equal(ended.log.length, 2);
});

test('the retired Jin deck: the hopeless hands from review are no longer keeps', () => {
  const file = path.join(__dirname, 'retired_jin_gitaxias.json');
  const d = JSON.parse(fs.readFileSync(file, 'utf8'));
  const hands = [
    ['Temple of the False God', 'Mox Diamond', 'Lotus Petal', 'Fabricate', 'Steel Hellkite', 'Karn Liberated',
      'Blightsteel Colossus'],
    ['Ancient Tomb', 'War Room', 'Mox Opal', 'Fabricate', 'Wurmcoil Engine', 'Karn Liberated', 'Shark Typhoon'],
    ['Tolaria West', 'Temple of the False God', 'Sol Ring', 'Blightsteel Colossus', 'Myr Battlesphere',
      'Karn Liberated', 'Wurmcoil Engine'],
  ];
  for (const hand of hands) assert.notEqual(Core.judgeHand(d, hand).verdict, 'keep', hand.join(', '));
});

// Hands from the deck reviews that the rule of thumb used to get wrong.
// [deck, verdict it must give, or "!verdict" it must not give, the seven cards]
const REVIEWED = [
  ['lurrus', '!keep', 'Jet Medallion', 'Plague Belcher', 'Sanguine Bond', 'Diabolic Tutor', 'The Soul Stone', 'Blood Artist', 'Swamp'],
  ['lurrus', '!keep', 'Ancient Tomb', 'Phyrexian Tower', 'Chrome Mox', 'Sol Ring', 'Skullclamp', 'Nim Deathmantle', "Ashnod's Altar"],
  ['lurrus', '!ship', 'Sheoldred, the Apocalypse', 'Dark Ritual', 'Corpse Dance', 'Swamp', 'Mana Vault', 'Necropotence', 'Grave Pact'],
  ['retired_arzakon', '!keep', 'Plains', 'Mox Diamond', 'Arcane Signet', 'Tinker', 'Doomsday', 'Near-Death Experience', 'Pact of Negation'],
  ['retired_arzakon', '!ship', 'Island', 'Plains', 'Hallowed Fountain', 'Mana Crypt', 'Tinker', 'Pact of Negation', 'Force of Will'],
  ['retired_arzakon', '!keep', 'Swamp', 'Plains', 'Sol Ring', 'Diabolic Intent', 'Silence', 'Pact of Negation', 'Near-Death Experience'],
  ['tymna_esior', '!keep', 'Talisman of Hierarchy', 'City of Shadows', 'Replenish', 'The Queen of Dale', 'Gifts Ungiven', 'Elspeth Conquers Death', "Hall of Heliod's Generosity"],
  ['tymna_esior', 'ship', 'City of Shadows', 'Sol Ring', 'Arcane Signet', 'Talisman of Hierarchy', 'Entomb', 'Replenish', 'Test of Endurance'],
  ['tymna_esior', '!ship', 'Talisman of Hierarchy', 'Island', 'Swamp', 'Rhystic Study', "Hall of Heliod's Generosity", 'Cyclonic Rift', 'Elspeth Conquers Death'],
  ['noctis', 'ship', 'Solemn Simulacrum', 'Imotekh the Stormlord', 'Arcane Denial', 'Deadly Dispute', 'Swamp', 'Talisman of Dominance', 'Talisman of Progress'],
  ['noctis', '!ship', 'Barrin, Master Wizard', 'Plains', 'Spire of Industry', 'Sol Ring', 'Island', 'Pactdoll Terror', 'Emet-Selch of the Third Seat'],
  ['noctis', 'keep', 'Swamp', 'Sol Ring', 'Mox Opal', 'Ornithopter', 'Damnation', 'Counterspell', 'Myr Battlesphere'],
  ['noctis', 'ship', 'Swamp', 'Sol Ring', 'Mox Opal', 'Pactdoll Terror', 'Damnation', 'Counterspell', 'Myr Battlesphere'],
  ['noctis', 'ship', 'Damnation', 'Sol Ring', 'Mox Opal', 'Ornithopter', 'Pactdoll Terror', 'Counterspell', 'Myr Battlesphere'],
  ['retired_lurrus_edicts', '!keep', 'Liliana the Repentant', 'Lotho, Corrupt Shirriff', 'Swamp', "Chainer's Edict", 'Animate Dead', 'Arcane Signet', 'Cabal Coffers'],
  ['retired_lurrus_edicts', '!keep', 'Massacre Wurm', 'Final Parting', 'The Masamune', 'Plaguecrafter', 'Sol Ring', 'Ash Barrens', 'Feed the Swarm'],
  ['retired_lurrus_edicts', '!ship', 'Reanimate', 'Entomb', 'Toxic Deluge', 'Sign in Blood', 'Swamp', 'Diabolic Intent', 'Priest of Forgotten Gods'],
  ['captain_sisay', 'ship', 'Elven Chorus', 'Heroic Intervention', 'Llanowar Elves', 'Delighted Halfling', 'Reki, the History of Kamigawa', 'Plains', 'Talisman of Unity'],
  ['captain_sisay', '!ship', 'Restoration Angel', "Akroma's Will", 'Puppet Strings', 'Forest', 'Witch Enchanter // Witch-Blessed Meadow', 'Sol Ring', 'Thousand-Year Elixir'],
  ['captain_sisay', '!keep', 'Llanowar Elves', 'Path to Exile', 'Heroic Intervention', 'Darksteel Mutation', 'Thousand-Year Elixir', 'Forest', "Karn's Bastion"],
  ['molecule_man', 'ship', 'Ugin, the Spirit Dragon', 'Endbringer', "Ulamog's Crusher", 'It That Heralds the End', 'Thought Vessel', 'Dark Depths', 'Grim Monolith'],
  ['molecule_man', 'ship', 'Wastes', 'Mind Stone', 'Thought Vessel', 'Scroll Rack', 'Ulamog, the Infinite Gyre', 'Kozilek, Butcher of Truth', 'Desolation Twin'],
  ['molecule_man', 'ship', 'Wastes', 'Everflowing Chalice', 'Mind Stone', 'Thought Vessel', 'Scroll Rack', 'Conduit of Ruin', 'Desolation Twin'],
  ['molecule_man', '!ship', "Ugin's Labyrinth", 'Wastes', 'Eldrazi Temple', 'It That Heralds the End', "Urza's Incubator", 'Desolation Twin', "Ulamog's Crusher"],
  ['molecule_man', '!ship', "Urza's Mine", "Urza's Power Plant", "Urza's Tower", 'Ulamog, the Infinite Gyre', 'Kozilek, Butcher of Truth', 'Desolation Twin', 'All Is Dust'],
  ['garth', 'keep', 'Forest', 'Mountain', 'Overgrown Tomb', 'Birds of Paradise', 'Captain Lannery Storm', 'Demonic Tutor', 'Terminate'],
  ['garth', 'ship', 'Forest', 'Delighted Halfling', 'Kiki-Jiki, Mirror Breaker', 'Rhystic Study', 'Deadeye Navigator', 'Blasphemous Act', 'Hellkite Tyrant'],
  ['garth', '!keep', 'Swamp', 'Island', 'Mountain', 'Hellkite Tyrant', 'Deadeye Navigator', 'Doubling Season', 'Zealous Conscripts'],
  ['vren', 'keep', 'Island', 'Swamp', 'Watery Grave', 'Arcane Signet', 'Preordain', 'Bitterblossom', 'Counterspell'],
  ['vren', 'ship', 'Swamp', 'Swamp', 'Swamp', 'Polymorph', 'Mystic Confluence', 'Rewind', 'Shark Typhoon'],
  ['vren', '!keep', 'Island', 'Island', 'Swamp', 'Sol Ring', 'Mass Polymorph', 'Kindred Dominance', 'Curtains\' Call'],
  ['retired_korvold', 'keep', 'Forest', 'Mountain', 'Overgrown Tomb', 'Birds of Paradise', 'Captain Lannery Storm', 'Demonic Tutor', 'Terminate'],
  ['retired_korvold', 'ship', 'Forest', 'Mana Crypt', 'Kiki-Jiki, Mirror Breaker', "Yawgmoth's Bargain", 'Old Gnawbone', 'Blasphemous Act', 'Hellkite Tyrant'],
  ['retired_korvold', '!keep', 'Swamp', 'Swamp', 'Mountain', 'Hellkite Tyrant', 'Old Gnawbone', 'Doubling Season', 'Zealous Conscripts'],
  ['retired_loot', 'ship', 'Mountain', 'Arcane Signet', 'Mind Stone', 'Quicksilver Amulet', "Teeka's Dragon", 'Terror of the Peaks', 'Helm of the Host'],
];
for (const [key, want, ...hand] of REVIEWED) {
  test(key + ': reviewed hand, ' + want + ': ' + hand.join(', '), () => {
    const folder = key.startsWith('retired_') ? __dirname : path.join(__dirname, '..', 'decks');
    const d = JSON.parse(fs.readFileSync(path.join(folder, key + '.json'), 'utf8'));
    for (const name of hand) assert.ok(d.cards.some((c) => c.name === name), name + ' is not in the deck');
    const { verdict } = Core.judgeHand(d, hand);
    if (want[0] === '!') assert.notEqual(verdict, want.slice(1));
    else assert.equal(verdict, want);
  });
}

// The shipped decks: every item can be asked and answered, and no rule of thumb
// contradicts a written hand.
const shipped = path.join(__dirname, '..', 'decks');
for (const file of fs.existsSync(shipped) ? fs.readdirSync(shipped).filter((f) => f.endsWith('.json') && f !== 'index.json') : []) {
  const d = JSON.parse(fs.readFileSync(path.join(shipped, file), 'utf8'));

  test(file + ': every item can be asked and has a winning answer', () => {
    const rng = seeded(12);
    for (const item of Core.listItems(d)) {
      const options = item.drill === 'job'
        ? Core.jobOptions(d, Core.findItem(d, item.id).data, rng)
        : item.drill === 'third' ? Core.findItem(d, item.id).data.options : ['keep', 'ship'];
      if (item.drill === 'job') assert.equal(options.length, 4, item.id);
      assert.ok(options.some((o) => Core.grade(d, item.id, o) === 'right'), item.id);
    }
  });

  test(file + ': the rule of thumb never says the opposite of a written hand', () => {
    for (const hand of d.hands) {
      const { verdict } = Core.judgeHand(d, hand.cards);
      assert.ok(verdict === 'open' || verdict === hand.call, hand.id + ': ' + verdict + ' vs ' + hand.call);
    }
  });
}
