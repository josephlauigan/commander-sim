// Pure logic for the piloting trainer: no DOM, no storage, no clock of its own.
// Loaded by index.html as window.TrainerCore and by the tests as a CommonJS module.
(function (root) {
  'use strict';

  const SESSION_SIZE = 10;
  const RETRY_GAP = 3;              // questions between a miss and its return
  const GAPS = [1, 3, 7, 16];       // days until due, for boxes 1 to 4
  const KNOWN_BOX = 3;              // "known well": due a week or more out
  const OPTION_COUNT = 4;
  const DRILLS = ['job', 'hand', 'third'];
  const HAND_SIZE = 7;
  const OUTCOMES = ['right', 'ok', 'open', 'wrong'];
  const DATE = /^\d{4}-\d{2}-\d{2}$/;

  /* ---------- dates (local, never UTC) ---------- */

  function pad(n) { return String(n).padStart(2, '0'); }

  function localDate(d) {
    const date = d || new Date();
    return date.getFullYear() + '-' + pad(date.getMonth() + 1) + '-' + pad(date.getDate());
  }

  function addDays(day, n) {
    const [y, m, d] = day.split('-').map(Number);
    return localDate(new Date(y, m - 1, d + n, 12));
  }

  /* ---------- small helpers ---------- */

  function shuffle(list, rng) {
    const a = list.slice();
    for (let i = a.length - 1; i > 0; i--) {
      const j = Math.floor(rng() * (i + 1));
      [a[i], a[j]] = [a[j], a[i]];
    }
    return a;
  }

  function cardMap(deck) {
    return new Map(deck.cards.map((c) => [c.name, c]));
  }

  function isLand(card) {
    return /\bLand\b/.test(String(card.type).split('//')[0]);
  }

  // The commander field is one card name, or partners joined by " and ", " + " or " & ".
  // In the order they are written.
  function commanderNames(deck) {
    const whole = String(deck.commander || '');
    if (deck.cards.some((c) => c.name === whole)) return [whole];
    const seps = [' and ', ' + ', ' & '];
    const found = (n) => seps.some((a) => whole.startsWith(n + a) || whole.endsWith(a + n)
      || seps.some((b) => whole.includes(a + n + b)));
    return deck.cards.map((c) => c.name).filter(found).sort((a, b) => whole.indexOf(a) - whole.indexOf(b));
  }

  /* ---------- hands ---------- */

  function library(deck) {
    const commanders = new Set(commanderNames(deck));
    const out = [];
    for (const card of deck.cards) {
      if (commanders.has(card.name)) continue;
      for (let i = 0; i < card.qty; i++) out.push(card.name);
    }
    return out;
  }

  // Sample without replacement (partial Fisher-Yates).
  function dealHand(lib, rng, size) {
    const a = lib.slice();
    const n = Math.min(size || HAND_SIZE, a.length);
    for (let i = 0; i < n; i++) {
      const j = i + Math.floor(rng() * (a.length - i));
      [a[i], a[j]] = [a[j], a[i]];
    }
    return a.slice(0, n);
  }

  // Lands first, then by mana value, then by name: how a player would fan a hand.
  function sortHand(deck, names) {
    const map = cardMap(deck);
    return names.slice().sort((a, b) => {
      const x = map.get(a);
      const y = map.get(b);
      return (isLand(y) - isLand(x)) || (x.mv - y.mv) || a.localeCompare(b);
    });
  }

  // The rocks this hand can cast from its own lands, cheapest first. A coloured cost needs a
  // main-colour land, or a rock that is already working and makes that colour. A "not_for_one"
  // rock never pays for the next one.
  function workingRocks(rocks, map, lands, colourLand, isBlue, shaky) {
    let mana = lands;
    let coloured = colourLand;
    const working = [];
    const waiting = rocks.slice().sort((a, b) => map.get(a).mv - map.get(b).mv);
    for (let i = 0; i < waiting.length; i++) {
      const card = map.get(waiting[i]);
      if (card.mv > mana || (/[WUBRG]/.test(card.cost) && !coloured)) continue;
      const adds = (card.text.match(/Add ((?:\{[WUBRGC]\})+)/g) || [])
        .map((s) => (s.match(/\{/g) || []).length);
      if (!shaky(waiting[i])) mana += Math.max(1, ...adds);
      coloured = coloured || isBlue(waiting[i]);
      working.push(waiting[i]);
      waiting.splice(i, 1);
      i = -1;
    }
    return working;
  }

  // The rule of thumb for a random seven. SHIP is tested first, and the first entry of
  // shipReasons, keepReasons or openReasons is what decided it. Optional in the checklist:
  // "lands", "no_blue_ok" (groups that excuse having no blue), "weak_blue" (never a keep if
  // these are the only blue), "not_for_one" (rocks that do not make up for a missing land),
  // "dead_lands" (lands that make no mana by themselves: not counted), "also_lands" (spells with
  // a land on the back: counted), "check_mana" (a rock counts only if this hand can cast it),
  // "second" (another source a keep needs) and "starts" (fast starts that lift a ship; one with
  // "keep", the reason in words, makes a hand with too few lands a keep).
  function judgeHand(deck, names) {
    const map = cardMap(deck);
    const list = deck.checklist || {};
    const cards = names.map((n) => map.get(n)).filter(Boolean);
    const among = (key, n) => (list[key] || []).includes(n);
    const inHand = (key) => names.filter((n) => among(key, n));
    const checks = {
      blue: inHand('blue'),
      rock: inHand('rock'),
      tutor: inHand('tutor'),
      engine: inHand('engine'),
      combo: inHand('combo'),
      pairs: (list.pairs || []).filter((p) => p.piece === p.tutor
        ? names.filter((n) => n === p.piece).length > 1
        : names.includes(p.piece) && names.includes(p.tutor)),
    };
    const landish = (c) => isLand(c) || among('also_lands', c.name);
    const lands = cards.filter((c) => landish(c) && !among('dead_lands', c.name)).length;
    const nonland = cards.filter((c) => !isLand(c));
    const working = list.check_mana
      ? workingRocks(checks.rock, map, lands,
        cards.some((c) => landish(c) && among('blue', c.name)), (n) => among('blue', n), (n) => among('not_for_one', n))
      : checks.rock;
    const blueExcused = (list.no_blue_ok || []).some(
      (group) => group.length > 0 && group.every((n) => names.includes(n)));

    const shipReasons = [];
    const limits = list.lands;
    if (limits) {
      const spare = working.filter((n) => !among('not_for_one', n)).length;
      if (lands === 0) shipReasons.push('no-lands');
      else if (lands > limits.max) shipReasons.push('many-lands');
      else if (lands < limits.min && spare < limits.rocks_for_one) shipReasons.push('few-lands');
    } else if (cards.length && lands === cards.length) {
      shipReasons.push('all-lands');
    }
    if (!checks.blue.length && !blueExcused) shipReasons.push('no-blue');
    if (nonland.length && nonland.every((c) => c.mv >= 7)) shipReasons.push('all-expensive');

    // A "core" keep needs three different cards: one card cannot be both the blue source
    // and the rock, or the blue source and the tutor.
    const at = (fits) => names.map((n, i) => (fits(n) ? i : -1)).filter((i) => i >= 0);
    const blue = at((n) => among('blue', n));
    const rock = at((n) => working.includes(n));
    const third = at((n) => among('tutor', n) || among('engine', n));
    const three = blue.some((b) => rock.some((r) => r !== b && third.some((t) => t !== b && t !== r)));

    let keepReasons = [];
    const openReasons = [];
    if (three) keepReasons.push('core');
    else if (blue.length && rock.length && third.length) openReasons.push('shared-card');
    if (checks.blue.length && checks.pairs.length) keepReasons.push('pair');
    if (keepReasons.length && checks.blue.every((n) => among('weak_blue', n))) {
      keepReasons = [];
      openReasons.unshift('weak-blue');
    }
    // A coloured source that is only a rock the hand cannot cast is no source yet.
    if (keepReasons.length && checks.blue.every((n) => checks.rock.includes(n) && !working.includes(n))) {
      keepReasons = [];
      openReasons.unshift('uncast-source');
    }
    if (keepReasons.length && list.second && !names.some((n) => list.second.names.includes(n))) {
      keepReasons = [];
      openReasons.unshift('no-second');
    }
    const starts = (list.starts || []).filter((s) => s.all.every((n) => names.includes(n))
      && (!s.any || s.any.some((n) => names.includes(n))));
    const sure = limits && lands > 0 && lands < limits.min ? starts.find((s) => s.keep) : undefined;
    if (sure) {
      shipReasons.length = 0;
      openReasons.length = 0;
      keepReasons = ['start'];
    } else if (starts.length && shipReasons.length) {
      shipReasons.length = 0;
      keepReasons = [];
      openReasons.unshift('start');
    }

    const verdict = shipReasons.length ? 'ship' : keepReasons.length ? 'keep' : 'open';
    return { verdict, lands, checks, shipReasons, keepReasons, openReasons, startWhy: sure ? sure.keep : '' };
  }

  /* ---------- items and questions ---------- */

  function listItems(deck) {
    const out = [];
    for (const c of deck.cards) {
      if (c.quiz !== false) out.push({ id: 'job:' + c.name, drill: 'job', ref: c.name });
    }
    for (const h of deck.hands || []) out.push({ id: 'hand:' + h.id, drill: 'hand', ref: h.id });
    for (const t of (deck.third && deck.third.items) || []) {
      out.push({ id: 'third:' + t.id, drill: 'third', ref: t.id });
    }
    return out;
  }

  // { drill, ref, data } for an item id, or null if the deck no longer has it.
  function findItem(deck, id) {
    const at = String(id).indexOf(':');
    const drill = String(id).slice(0, at);
    const ref = String(id).slice(at + 1);
    let data = null;
    if (drill === 'job') data = deck.cards.find((c) => c.name === ref && c.quiz !== false);
    else if (drill === 'hand') data = (deck.hands || []).find((h) => h.id === ref);
    else if (drill === 'third') data = ((deck.third && deck.third.items) || []).find((t) => t.id === ref);
    return data ? { id, drill, ref, data } : null;
  }

  // Four jobs: the right one and three that the card does not also do.
  function jobOptions(deck, card, rng) {
    const also = new Set(card.also || []);
    const others = deck.jobs.map((j) => j.id).filter((id) => id !== card.job && !also.has(id));
    const wrong = shuffle(others, rng).slice(0, OPTION_COUNT - 1);
    return shuffle([card.job, ...wrong], rng);
  }

  function optionsFor(deck, item, rng) {
    if (item.drill === 'job') return jobOptions(deck, item.data, rng);
    if (item.drill === 'third') return shuffle(item.data.options, rng);
    return ['keep', 'ship'];
  }

  // 'right', 'ok' (also counts), 'open' (guide does not settle it: no miss) or 'wrong'.
  function grade(deck, id, choice) {
    const item = findItem(deck, id);
    const d = item.data;
    if (item.drill === 'job') return choice === d.job ? 'right' : 'wrong';
    if (item.drill === 'hand') return choice === d.call ? 'right' : d.open ? 'open' : 'wrong';
    if (choice === d.best) return 'right';
    if ((d.ok || []).includes(choice)) return 'ok';
    return d.open ? 'open' : 'wrong';
  }

  /* ---------- Leitner scheduling ---------- */

  // A correct answer only moves a card up when the card was due (or new), so that
  // extra practice on the same day does not skip the spacing.
  function schedule(record, outcome, today) {
    const r = record ? Object.assign({}, record) : { box: 0, due: today, seen: 0, missed: 0 };
    const due = r.due <= today;
    r.seen += 1;
    if (outcome === 'wrong') {
      r.box = 0;
      r.due = today;
      r.missed += 1;
    } else if (outcome === 'open') {
      if (due) r.due = addDays(today, 1);
    } else if (due) {
      r.box = Math.min(r.box + 1, GAPS.length);
      r.due = addDays(today, GAPS[r.box - 1]);
    }
    return r;
  }

  function interleave(lists) {
    const out = [];
    for (let i = 0; lists.some((l) => i < l.length); i++) {
      for (const l of lists) if (i < l.length) out.push(l[i]);
    }
    return out;
  }

  // Due items first, then new ones, then (to fill) those due soonest; drills take turns.
  function buildSession(items, records, today, size, rng) {
    const order = shuffle(DRILLS, rng);
    const byDue = (a, b) => {
      const x = records[a.id];
      const y = records[b.id];
      return x.due.localeCompare(y.due) || x.box - y.box;
    };
    const mixed = (subset, sort) => interleave(order.map((drill) => {
      const group = shuffle(subset.filter((i) => i.drill === drill), rng);
      return sort ? group.sort(sort) : group;
    }));
    const due = items.filter((i) => records[i.id] && records[i.id].due <= today);
    const fresh = items.filter((i) => !records[i.id]);
    const later = items.filter((i) => records[i.id] && records[i.id].due > today);
    return [...mixed(due, byDue), ...mixed(fresh), ...mixed(later, byDue)]
      .slice(0, size)
      .map((i) => i.id);
  }

  function insertRetry(queue, pos, id) {
    queue.splice(Math.min(pos + 1 + RETRY_GAP, queue.length), 0, { id, retry: true });
  }

  function progress(deck, records, today) {
    const out = {};
    for (const drill of DRILLS) out[drill] = { total: 0, seen: 0, due: 0, known: 0 };
    for (const item of listItems(deck)) {
      const p = out[item.drill];
      const r = records[item.id];
      p.total += 1;
      if (!r) continue;
      p.seen += 1;
      if (r.due <= today) p.due += 1;
      if (r.box >= KNOWN_BOX) p.known += 1;
    }
    return out;
  }

  /* ---------- saved data ---------- */

  // Item records that can be scheduled; anything damaged is dropped, so it is asked again.
  function cleanRecords(items) {
    const out = {};
    if (!items || typeof items !== 'object' || Array.isArray(items)) return out;
    const count = (n) => (Number.isInteger(n) && n > 0 ? n : 0);
    for (const [id, r] of Object.entries(items)) {
      if (r && Number.isInteger(r.box) && r.box >= 0 && r.box <= GAPS.length
          && typeof r.due === 'string' && DATE.test(r.due)) {
        out[id] = { box: r.box, due: r.due, seen: count(r.seen), missed: count(r.missed) };
      }
    }
    return out;
  }

  // Whatever was stored, as a state the page can use. The drill session and the random hand
  // are kept side by side (an older save held a random hand in "session").
  function cleanState(raw) {
    const s = raw && raw.v === 1 ? raw : {};
    let session = s.session || null;
    let random = s.random || null;
    let showing = s.showing === 'random' ? 'random' : 'session';
    if (session && session.mode === 'random') {
      random = random || session;
      session = null;
      showing = 'random';
    }
    return { v: 1, items: cleanRecords(s.items), session, random, showing, inSession: !!s.inSession };
  }

  /* ---------- session state (plain data, safe to store) ---------- */

  function prepare(deck, session, rng) {
    const item = findItem(deck, session.queue[session.pos].id);
    session.options = optionsFor(deck, item, rng);
    session.answer = null;
  }

  function startSession(deck, records, drill, today, rng) {
    const items = listItems(deck).filter((i) => drill === 'mix' || i.drill === drill);
    const ids = buildSession(items, records, today, SESSION_SIZE, rng);
    if (!ids.length) return null;
    const session = {
      mode: 'session',
      drill,
      queue: ids.map((id) => ({ id, retry: false })),
      pos: 0,
      options: null,
      answer: null,
      log: [],
      done: false,
    };
    prepare(deck, session, rng);
    return session;
  }

  // Grades the current question once; updates records and queues a retry on a miss.
  function submit(deck, session, records, choice, today) {
    if (session.done || session.answer || !session.options.includes(choice)) return session.answer;
    const entry = session.queue[session.pos];
    const outcome = grade(deck, entry.id, choice);
    records[entry.id] = schedule(records[entry.id], outcome, today);
    if (outcome === 'wrong') insertRetry(session.queue, session.pos, entry.id);
    session.log.push({ id: entry.id, outcome, retry: entry.retry });
    session.answer = { choice, outcome };
    return session.answer;
  }

  function advance(deck, session, rng) {
    if (session.pos + 1 >= session.queue.length) {
      session.done = true;
      return false;
    }
    session.pos += 1;
    prepare(deck, session, rng);
    return true;
  }

  // "Question 3 of 10": retries are extra and do not count.
  function position(session) {
    return {
      number: session.queue.slice(0, session.pos + 1).filter((e) => !e.retry).length,
      total: session.queue.filter((e) => !e.retry).length,
      retry: !!session.queue[session.pos].retry,
    };
  }

  function startRandom(deck, rng) {
    return { mode: 'random', hand: sortHand(deck, dealHand(library(deck), rng)), answer: null };
  }

  // A stored session or random hand, checked against the current deck. Null if it
  // cannot be resumed.
  function restore(deck, saved, rng) {
    try {
      if (saved.mode === 'random') {
        const names = cardMap(deck);
        const answered = saved.answer === null || ['keep', 'ship'].includes(saved.answer.choice);
        return answered && saved.hand.length && saved.hand.every((n) => names.has(n)) ? saved : null;
      }
      if (saved.mode !== 'session') return null;
      const { queue, log, answer } = saved;
      if (!queue.length || !queue.every((e) => typeof e.retry === 'boolean' && findItem(deck, e.id))) return null;
      if (!Number.isInteger(saved.pos) || !queue[saved.pos]) return null;
      const logged = (l) => OUTCOMES.includes(l.outcome) && typeof l.retry === 'boolean'
        && queue.some((e) => e.id === l.id);
      if (!log.every(logged)) return null;
      if (answer !== null && !OUTCOMES.includes(answer.outcome)) return null;
      const item = findItem(deck, queue[saved.pos].id);
      const valid = optionsFor(deck, item, () => 0);
      const fits = Array.isArray(saved.options) && saved.options.length > 0 && (item.drill === 'job'
        ? saved.options.includes(item.data.job)
          && saved.options.every((o) => deck.jobs.some((j) => j.id === o))
        : saved.options.length === valid.length && saved.options.every((o) => valid.includes(o)));
      if (fits) return answer && !saved.options.includes(answer.choice) ? null : saved;
      // The deck changed under this question. One already graded is passed over, not asked twice.
      if (!answer) prepare(deck, saved, rng);
      else advance(deck, saved, rng);
      return saved;
    } catch (e) {
      return null;
    }
  }

  /* ---------- text ---------- */

  function escapeRegExp(s) { return s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'); }

  // Splits text into plain runs, mana symbols and card names (longest name wins).
  function tokenize(text, names) {
    const sorted = (names || []).slice().sort((a, b) => b.length - a.length);
    const parts = ['\\{([^{}]+)\\}'];
    if (sorted.length) {
      parts.push('(?<![\\p{L}\\p{N}])(' + sorted.map(escapeRegExp).join('|') + ')(?![\\p{L}\\p{N}])');
    }
    const re = new RegExp(parts.join('|'), 'gu');
    const out = [];
    let last = 0;
    const s = String(text == null ? '' : text);
    for (const m of s.matchAll(re)) {
      if (m.index > last) out.push({ t: 'text', v: s.slice(last, m.index) });
      out.push(m[1] !== undefined ? { t: 'sym', v: m[1] } : { t: 'name', v: m[2] });
      last = m.index + m[0].length;
    }
    if (last < s.length) out.push({ t: 'text', v: s.slice(last) });
    return out;
  }

  function symbolLabel(sym) {
    const colors = { W: 'white', U: 'blue', B: 'black', R: 'red', G: 'green', C: 'colorless' };
    if (colors[sym]) return 'one ' + colors[sym] + ' mana';
    if (/^\d+$/.test(sym)) return sym + ' generic mana';
    if (sym === 'T') return 'tap';
    if (sym === 'Q') return 'untap';
    if (sym === 'X') return 'X mana';
    return sym.split('/').map((s) => colors[s] || (s === 'P' ? 'life' : s)).join(' or ') + ' mana';
  }

  const core = {
    SESSION_SIZE, RETRY_GAP, GAPS, KNOWN_BOX, DRILLS, HAND_SIZE,
    localDate, addDays, shuffle, cardMap, isLand, commanderNames, library, dealHand, sortHand,
    judgeHand, listItems, findItem, jobOptions, grade, schedule, buildSession, insertRetry,
    cleanRecords, cleanState,
    progress, startSession, submit, advance, position, startRandom, restore, tokenize, symbolLabel,
  };

  if (typeof module === 'object' && module.exports) module.exports = core;
  else root.TrainerCore = core;
})(this);
