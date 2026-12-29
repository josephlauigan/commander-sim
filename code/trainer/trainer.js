// Screens for the piloting trainer. All deck text goes in through textContent.
(function () {
  'use strict';

  const Core = window.TrainerCore;
  const INDEX_URL = 'decks/index.json';
  const PREFIX = 'piloting-trainer:v1:';       // + deck key
  const LAST_DECK = 'piloting-trainer:last-deck';
  const PICTURE_WAIT_MS = 4000;                // then the deck starts without its pictures
  const TAP_GUARD_MS = 300;                    // a second tap must not answer the next question
  const rng = Math.random;

  const app = document.getElementById('app');
  const dialog = document.getElementById('card');

  let index = [];            // [{ key, name }], in picker order
  let chosen = '';           // key of the deck being shown or loaded
  let deck = null;
  let cards = null;          // name -> card
  let jobs = null;           // id -> job
  let names = [];
  let pictures = {};         // name -> picture addresses, front first; empty when the deck has none
  let key = '';
  let state = Core.cleanState(null);
  let drawnAt = 0;           // when the current question was put on screen
  let storageWorks = true;
  let view = 'home';
  let mapFocus = null;       // { job, card, back }
  let cardStack = [];
  let opener = null;

  /* ---------- storage ---------- */

  // What is stored under a key: null when storage cannot be read at all, and
  // { value: null } when there is nothing usable there.
  function read(name) {
    let raw;
    try {
      raw = window.localStorage.getItem(name);
    } catch (e) {
      storageWorks = false;
      return null;
    }
    try {
      return { value: JSON.parse(raw) };
    } catch (e) {
      return { value: null };
    }
  }

  function write(name, value) {
    try {
      window.localStorage.setItem(name, JSON.stringify(value));
    } catch (e) {
      storageWorks = false;
    }
  }

  function load() {
    const stored = read(key);
    state = Core.cleanState(stored && stored.value);
  }

  // Takes in what other tabs have saved since. Memory is all there is if saving fails.
  function refresh() {
    if (!storageWorks) return;
    const stored = read(key);
    if (stored) state.items = Core.cleanState(stored.value).items;
  }

  // Item records are merged one by one: only those in "changes" overwrite what is stored.
  function save(changes) {
    refresh();
    Object.assign(state.items, changes);
    write(key, state);
  }

  const today = () => Core.localDate();

  // The question on screen: the drill session or the random hand.
  const active = () => (state.showing === 'random' ? state.random : state.session);
  const unanswered = () => view === 'question' && !!active() && !active().answer;

  /* ---------- DOM helpers ---------- */

  function h(tag, attrs, ...children) {
    const el = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs || {})) {
      if (v === null || v === undefined || v === false) continue;
      if (k === 'class') el.className = v;
      else if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
      else el.setAttribute(k, v === true ? '' : v);
    }
    for (const child of children.flat(Infinity)) {
      if (child === null || child === undefined || child === false) continue;
      el.append(child.nodeType ? child : document.createTextNode(String(child)));
    }
    return el;
  }

  const button = (label, cls, onclick, attrs) =>
    h('button', Object.assign({ type: 'button', class: cls, onclick }, attrs), label);

  function pip(sym) {
    const known = /^(W|U|B|R|G)$/.test(sym) ? ' pip-' + sym.toLowerCase() : '';
    const glyph = sym === 'T' ? '\u21B7' : sym === 'Q' ? '\u21B6' : sym;
    const wide = sym.length > 2 ? ' pip-wide' : '';
    const tap = sym === 'T' || sym === 'Q' ? ' pip-tap' : '';
    return h('span', { class: 'pip' + known + wide + tap, role: 'img', 'aria-label': Core.symbolLabel(sym) },
      h('span', { 'aria-hidden': 'true' }, glyph));
  }

  // Deck text with mana symbols drawn and, unless plain, card names made tappable.
  function rich(text, plain) {
    return Core.tokenize(text, plain ? [] : names).map((tok) => {
      if (tok.t === 'sym') return pip(tok.v);
      if (tok.t === 'name') return nameLink(tok.v);
      return document.createTextNode(tok.v);
    });
  }

  function nameLink(name, label) {
    if (!cards.has(name)) return document.createTextNode(label || name);
    return button(label || name, 'namelink', (e) => openCard(name, e.currentTarget));
  }

  const cost = (value) => h('span', { class: 'cost' }, rich(value || '', true));

  // A card picture. One that does not load takes itself away, and "gone" tidies up after it.
  function picture(src, alt, gone) {
    const img = h('img', { src, alt, width: 488, height: 680, loading: 'lazy' });
    img.addEventListener('error', () => { img.remove(); if (gone) gone(); });
    return img;
  }

  const picturesOf = (name) => (Object.hasOwn(pictures, name) ? pictures[name] : []);

  // A card as a title bar: the whole strip opens the card.
  function strip(name, extra) {
    const c = cards.get(name);
    if (!c) return h('li', {}, h('span', { class: 'strip' }, name));
    const [file] = picturesOf(name);
    const el = h('button', {
      type: 'button', class: 'strip' + (file ? ' has-art' : '') + (extra || ''), 'data-card': name,
      onclick: (e) => openCard(name, e.currentTarget),
    },
    file ? picture(file, '', () => el.classList.remove('has-art')) : null,
    h('span', { class: 'strip-name' }, name),
    cost(c.cost),
    h('span', { class: 'strip-type' }, c.type));
    return h('li', {}, el);
  }

  const strips = (list, cls) => h('ul', { class: 'strips ' + (cls || '') }, list.map((n) => strip(n)));

  // The card as text, or its pictures with that text folded away under them. In a question the
  // picture is small and a tap opens the card; in the card dialog every side is shown full width.
  function cardFace(card, titleId) {
    const text = String(card.text || '').split('\n').filter(Boolean);
    const title = h('div', { class: 'face-title' },
      h('h2', { id: titleId || null }, card.name),
      cost(card.cost));
    const rules = [
      h('p', { class: 'face-type' }, card.type),
      h('div', { class: 'face-text' }, text.map((line) => h('p', {}, reminder(line)))),
    ];
    const files = picturesOf(card.name);
    if (!files.length) return h('article', { class: 'face' }, title, rules);
    const fold = h('details', { class: 'face-fold' }, h('summary', {}, 'Card text'), rules);
    const gone = () => {
      if (el.querySelector('img')) return;
      el.querySelector('.face-pics').remove();
      fold.open = true;
    };
    const pics = titleId
      ? h('div', { class: 'face-pics' }, files.map((f) => picture(f, 'Picture of ' + card.name, gone)))
      : h('button', {
        type: 'button', class: 'face-pics', 'aria-label': 'Look closer at ' + card.name,
        onclick: (e) => openCard(card.name, e.currentTarget),
      }, picture(files[0], '', gone));
    const el = h('article', { class: 'face pictured' }, title, pics, fold);
    return el;
  }

  // Reminder text in parentheses is set in italics.
  function reminder(line) {
    return line.split(/(\([^()]*\))/).filter(Boolean).map((part) =>
      part.startsWith('(') ? h('em', {}, rich(part, true)) : h('span', {}, rich(part, true)));
  }

  // An opening hand: card pictures side by side when there are any, else title bars.
  const handCards = (list) => strips(list, list.some((n) => picturesOf(n).length) ? 'pics' : '');

  /* ---------- card dialog ---------- */

  function note(title, body) {
    return body ? h('div', { class: 'note' }, h('h3', {}, title), h('p', {}, rich(body))) : null;
  }

  function jobNotes(card) {
    const partners = (card.partners || []).filter((n) => cards.has(n));
    return [
      note('Role', card.role),
      partners.length
        ? h('div', { class: 'note' }, h('h3', {}, 'Partners'),
          h('ul', { class: 'chips' }, partners.map((n) =>
            h('li', {}, button(n, 'chip', (e) => openCard(n, e.currentTarget))))))
        : null,
      note('When it is bad', card.bad),
      note('Without it', card.without),
    ];
  }

  function renderDialog() {
    const card = cards.get(cardStack[cardStack.length - 1]);
    const also = (card.also || []).map((id) => jobs.get(id).name);
    dialog.replaceChildren(
      h('div', { class: 'dialog-bar' },
        cardStack.length > 1
          ? button('Back', 'btn', () => { cardStack.pop(); renderDialog(); })
          : h('span'),
        button('Close', 'btn', () => dialog.close(), { id: 'card-close' })),
      cardFace(card, 'card-title'),
      card.qty > 1 ? h('p', { class: 'muted' }, card.qty + ' copies in the deck') : '',
      // Until the question is answered only the card itself is shown: its notes give answers away.
      unanswered()
        ? h('p', { class: 'muted' }, 'Answer the question to see this card\u2019s job notes.')
        : h('div', { class: 'notes' },
          h('div', { class: 'note' }, h('h3', {}, 'Job'),
            h('p', {}, h('strong', {}, jobs.get(card.job).name),
              also.length ? '. Also: ' + also.join(', ') : '')),
          jobNotes(card)));
    dialog.scrollTop = 0;
    document.getElementById('card-close').focus({ preventScroll: true });
  }

  function openCard(name, from) {
    if (!cards.has(name)) return;
    if (!dialog.open) {
      opener = from;
      cardStack = [name];
      dialog.showModal();
    } else {
      cardStack.push(name);
    }
    renderDialog();
  }

  dialog.addEventListener('close', () => {
    cardStack = [];
    if (opener && opener.isConnected) opener.focus({ preventScroll: true });
  });
  dialog.addEventListener('click', (e) => { if (e.target === dialog) dialog.close(); });

  /* ---------- screens ---------- */

  function show(next, ...children) {
    view = next;
    app.className = 'view-' + next;
    app.replaceChildren(...children.flat(Infinity).filter(Boolean));
    // The map would give away the answer to an open question, so it waits until the answer is in.
    document.getElementById('nav-map').hidden = unanswered();
    document.getElementById('nav-home').toggleAttribute('aria-current', next === 'home');
    document.getElementById('nav-map').toggleAttribute('aria-current', next === 'map');
  }

  function focusHeading() {
    const el = app.querySelector('h1');
    window.scrollTo(0, 0);
    if (el) el.focus({ preventScroll: true });
  }

  const heading = (text, cls) => h('h1', { tabindex: '-1', class: cls || null }, rich(text));

  const drillName = (drill) => drill === 'job' ? 'Name the job'
    : drill === 'hand' ? 'Keep or ship' : (deck.third && deck.third.title) || 'Third drill';

  function goHome() {
    state.inSession = false;
    mapFocus = null;
    save();
    renderHome();
    focusHeading();
  }

  function renderHome(confirmReset) {
    const stats = Core.progress(deck, state.items, today());
    const s = state.session;

    const row = (drill, actions) => {
      const p = stats[drill];
      if (!p.total) return null;
      return h('li', { class: 'drill' },
        h('div', {},
          h('h3', {}, drillName(drill)),
          h('p', { class: 'stats' },
            'Seen ' + p.seen + ' of ' + p.total + '. Due today ' + p.due + '. Known well ' + p.known + '.')),
        h('div', { class: 'drill-actions' }, actions));
    };
    const practise = (drill, label) => button(label, 'btn', () => begin(drill), {
      id: 'practise-' + drill, 'aria-label': label + ': ' + drillName(drill),
    });

    const resume = (showing, label, id) => button(label, 'btn wide', () => {
      state.showing = showing;
      state.inSession = true;
      save();
      renderCurrent();
    }, { id });

    const commanders = Core.commanderNames(deck);
    const commanderLine = commanders.length === 1 && commanders[0] === deck.name ? null
      : h('p', { class: 'commander' }, commanders.length > 1 ? 'Commanders: ' : 'Commander: ',
        commanders.map((n, i) => [i ? ' and ' : '', nameLink(n)]));

    const picker = index.length > 1
      ? h('p', { class: 'picker' },
        h('label', { for: 'deck' }, 'Deck'),
        h('select', { id: 'deck', onchange: (e) => openDeck(e.target.value) },
          index.map((d) => h('option', { value: d.key, selected: d.key === chosen }, d.name))))
      : null;

    show('home',
      h('section', { class: 'hero' },
        picker,
        h('h1', { tabindex: '-1' }, deck.name),
        commanderLine,
        h('p', { class: 'summary' }, rich(deck.summary)),
        button('Start 10 questions', 'btn primary big', () => begin('mix'), { id: 'start' }),
        s && !s.done ? resume('session',
          'Resume at question ' + Core.position(s).number + ' of ' + Core.position(s).total, 'resume') : null,
        state.random && !state.random.answer
          ? resume('random', 'Return to the random hand', 'resume-random') : null),
      h('section', {},
        h('h2', {}, 'Practise one drill'),
        h('ul', { class: 'drills' },
          row('job', practise('job', 'Practise')),
          stats.hand.total
            ? row('hand', [practise('hand', 'Written hands'),
              button('Random sevens', 'btn', beginRandom, { id: 'random' })])
            : h('li', { class: 'drill' },
              h('div', {}, h('h3', {}, drillName('hand'))),
              h('div', { class: 'drill-actions' },
                button('Random sevens', 'btn', beginRandom, { id: 'random' }))),
          row('third', practise('third', 'Practise'))),
        button('See the engine map', 'btn wide', () => openMap(null), { id: 'to-map' })),
      h('section', { class: 'reset' },
        storageWorks ? null
          : h('p', { class: 'muted' }, 'This browser is not saving progress. It will be lost when you close the page.'),
        confirmReset
          ? h('div', { class: 'confirm', role: 'group', 'aria-labelledby': 'reset-q' },
            h('p', { id: 'reset-q' }, 'Reset all progress for this deck?'),
            button('Yes, reset it', 'btn danger', () => {
              state = Core.cleanState(null);
              write(key, state);
              renderHome();
              focusHeading();
            }, { id: 'reset-yes' }),
            button('Keep my progress', 'btn', () => {
              renderHome();
              document.getElementById('reset').focus();
            }, { id: 'reset-no' }))
          : button('Reset progress', 'btn quiet', () => {
            renderHome(true);
            document.getElementById('reset-no').focus();
          }, { id: 'reset' })));
  }

  /* ---------- sessions ---------- */

  function begin(drill) {
    refresh();
    const session = Core.startSession(deck, state.items, drill, today(), rng);
    if (!session) return;
    state.session = session;
    state.showing = 'session';
    state.inSession = true;
    save();
    renderCurrent();
  }

  function beginRandom() {
    state.random = Core.startRandom(deck, rng);
    state.showing = 'random';
    state.inSession = true;
    save();
    renderCurrent();
  }

  // Draws the current question, or the results. A new question starts the tap guard.
  function renderCurrent() {
    const s = active();
    if (!s) { renderHome(); return; }
    drawnAt = performance.now();
    if (s.mode === 'random') renderRandom();
    else if (s.done) renderSummary();
    else renderQuestion();
    focusHeading();
  }

  function notches(s) {
    const first = s.queue.filter((e) => !e.retry);
    const outcomes = new Map(s.log.filter((l) => !l.retry).map((l) => [l.id, l.outcome]));
    const current = s.queue[s.pos].id;
    return h('ol', { class: 'notches', 'aria-hidden': 'true' }, first.map((e) => {
      const o = outcomes.get(e.id);
      const cls = o === 'wrong' ? 'missed' : o === 'open' ? 'open' : o ? 'hit' : '';
      return h('li', { class: cls + (e.id === current ? ' now' : '') });
    }));
  }

  function answer(choice) {
    const s = active();
    if (s.answer) return;
    if (s.mode === 'random') {
      s.answer = { choice };
      save();
      renderRandom();
    } else {
      const { id } = s.queue[s.pos];
      refresh();
      Core.submit(deck, s, state.items, choice, today());
      save({ [id]: state.items[id] });
      renderQuestion();
    }
    revealVerdict();
  }

  function revealVerdict() {
    const el = document.getElementById('verdict');
    if (!el) return;
    el.focus({ preventScroll: true });
    el.scrollIntoView({ block: 'nearest' });
  }

  function next() {
    const s = state.session;
    mapFocus = null;
    Core.advance(deck, s, rng);
    save();
    renderCurrent();
  }

  function optionClass(value, choice, isGood, isBest) {
    if (!active().answer) return 'option';
    let cls = 'option answered';
    if (isBest) cls += ' is-best';
    else if (isGood) cls += ' is-ok';
    if (value === choice) {
      cls += isGood || isBest || active().answer.outcome === 'open' ? ' chosen' : ' chosen is-wrong';
    }
    return cls;
  }

  function optionButton(value, label, cls, mark) {
    // A tap (detail > 0; a key press has 0) just after the question appeared is the tail of a double tap.
    const pick = (e) => {
      if (e.detail > 0 && performance.now() - drawnAt < TAP_GUARD_MS) return;
      answer(value);
    };
    return button([h('span', {}, label), mark ? h('span', { class: 'mark' }, mark) : null], cls, pick, {
      'data-option': value,
      'aria-disabled': active().answer ? 'true' : null,
    });
  }

  function markFor(value, choice, best, ok, open) {
    if (!active().answer) return '';
    const bits = [];
    if (value === best) bits.push(open ? 'Suggested' : 'Right answer');
    else if (ok.includes(value)) bits.push('Also good');
    if (value === choice) bits.push('Your pick');
    return bits.join(', ');
  }

  const openLine = () =>
    h('p', { class: 'openline' }, 'The guide doesn\u2019t settle this one. Tell Claude if you play it differently.');

  function verdict(outcome, title, children) {
    return h('section', {
      id: 'verdict', class: 'verdict ' + outcome, tabindex: '-1', 'aria-live': 'polite',
    }, h('h2', {}, title), children);
  }

  function renderQuestion() {
    const s = state.session;
    const item = Core.findItem(deck, s.queue[s.pos].id);
    const pos = Core.position(s);
    const top = h('div', { class: 'where' },
      h('p', {}, pos.retry ? 'Again: one you missed' : 'Question ' + pos.number + ' of ' + pos.total,
        ' \u00B7 ', drillName(item.drill)),
      notches(s));
    const parts = item.drill === 'job' ? jobQuestion(item)
      : item.drill === 'hand' ? handQuestion(item) : thirdQuestion(item);
    const last = s.pos + 1 >= s.queue.length;
    show('question', top, parts,
      s.answer ? h('div', { class: 'nextbar' },
        button(last ? 'See results' : 'Next question', 'btn primary big', next, { id: 'next' })) : null);
  }

  function mapButton(jobId, cardName) {
    return button('See it on the map', 'btn', () => openMap({ job: jobId, card: cardName, back: true }),
      { id: 'see-map' });
  }

  function jobQuestion(item) {
    const s = state.session;
    const card = item.data;
    const a = s.answer;
    const options = h('div', { class: 'options grid', role: 'group', 'aria-label': 'Jobs' },
      s.options.map((id) => optionButton(id, jobs.get(id).name,
        optionClass(id, a && a.choice, false, id === card.job),
        markFor(id, a && a.choice, card.job, [], false))));
    let result = null;
    if (a) {
      const right = a.outcome === 'right';
      const also = (card.also || []).map((id) => jobs.get(id).name);
      result = verdict(a.outcome, right ? 'Right' : 'Not that one', [
        h('p', {}, 'The job is ', h('strong', {}, jobs.get(card.job).name), '.',
          also.length ? ' It also helps with: ' + also.join(', ') + '.' : ''),
        jobNotes(card),
        right ? null : mapButton(card.job, card.name),
      ]);
    }
    return [
      heading('What is this card\u2019s job?', 'ask'),
      h('div', { class: 'split' },
        h('div', {}, cardFace(card)),
        h('div', {}, options, result)),
    ];
  }

  function handButtons() {
    const a = active().answer;
    return h('div', { class: 'options calls', role: 'group', 'aria-label': 'Your call' },
      ['keep', 'ship'].map((v) => optionButton(v, v === 'keep' ? 'Keep' : 'Ship',
        a && a.choice === v ? 'option answered chosen' : a ? 'option answered' : 'option',
        a && a.choice === v ? 'Your call' : '')));
  }

  function handQuestion(item) {
    const hand = item.data;
    const a = state.session.answer;
    let result = null;
    if (a) {
      const call = hand.call === 'keep' ? 'Keep' : 'Ship';
      const title = a.outcome === 'right' ? 'Right: ' + call.toLowerCase()
        : a.outcome === 'open' ? 'Suggested call: ' + call.toLowerCase()
          : 'Not this time: ' + call.toLowerCase();
      result = verdict(a.outcome, title, [
        note('Plan', hand.plan),
        note('Why', hand.why),
        hand.open ? openLine() : null,
      ]);
    }
    return [
      heading('Keep or ship?', 'ask'),
      h('div', { class: 'split' },
        h('div', {}, handCards(hand.cards)),
        h('div', {}, handButtons(), result)),
    ];
  }

  function thirdQuestion(item) {
    const s = state.session;
    const q = item.data;
    const a = s.answer;
    const okList = q.ok || [];
    const shown = new Set([...q.board, ...q.hand, q.tutor]);
    const mentioned = (value) => cards.has(value) ? [] : Array.from(new Set(
      Core.tokenize(value, names).filter((t) => t.t === 'name' && !shown.has(t.v)).map((t) => t.v)));
    const options = h('ul', { class: 'options list', 'aria-label': 'Choices' }, s.options.map((value) =>
      h('li', {},
        optionButton(value, rich(value, true),
          optionClass(value, a && a.choice, okList.includes(value), value === q.best),
          markFor(value, a && a.choice, q.best, okList, q.open)),
        cards.has(value)
          ? button('Read', 'btn read', (e) => openCard(value, e.currentTarget),
            { 'aria-label': 'Read ' + value })
          : null,
        mentioned(value).length
          ? h('div', { class: 'chips mentioned' }, mentioned(value).map((n) =>
            button(n, 'chip', (e) => openCard(n, e.currentTarget), { 'aria-label': 'Read ' + n })))
          : null)));

    let result = null;
    if (a) {
      const title = a.outcome === 'right' ? 'Right'
        : a.outcome === 'ok' ? 'That works'
          : a.outcome === 'open' ? 'Suggested: ' + q.best : 'Not that one';
      const why = q.wrong && q.wrong[a.choice];
      const bestCard = cards.get(q.best) || cards.get(q.tutor);
      result = verdict(a.outcome, title, [
        a.outcome === 'ok' ? h('p', {}, 'The best choice is ', nameOrText(q.best), '.') : null,
        a.outcome === 'wrong' || a.outcome === 'open' ? note('Your pick', why) : null,
        a.outcome === 'wrong' ? h('p', {}, 'Best: ', nameOrText(q.best), '.') : null,
        note('Why', q.why),
        q.open ? openLine() : null,
        a.outcome === 'wrong' && bestCard ? mapButton(bestCard.job, bestCard.name) : null,
        a.outcome === 'wrong' && !bestCard
          ? button('See it on the map', 'btn', () => openMap({ back: true }), { id: 'see-map' }) : null,
      ]);
    }

    const area = (label, list) => h('div', { class: 'area' },
      h('h2', {}, label),
      list && list.length ? strips(list, 'compact') : h('p', { class: 'muted' }, 'Nothing'));

    return [
      heading(q.question, q.question.length > 60 ? 'ask long' : 'ask'),
      h('p', { class: 'intro' }, rich(deck.third.intro)),
      h('div', { class: 'split' },
        h('div', { class: 'table' },
          q.situation ? h('p', { class: 'situation' }, rich(q.situation)) : null,
          area('On the battlefield', q.board),
          area('In your hand', q.hand),
          q.mana ? h('p', { class: 'mana' }, h('strong', {}, 'Mana: '), rich(q.mana)) : null,
          q.tutor ? area('The tutor', [q.tutor]) : null),
        h('div', {}, options, result)),
    ];
  }

  const nameOrText = (value) => h('strong', {}, rich(value));

  /* ---------- random sevens ---------- */

  function checkRow(label, found) {
    return h('li', { class: found.length ? 'has' : 'lacks' },
      h('span', { class: 'check-label' }, label + ': '),
      found.length ? found.map((n, i) => [i ? ', ' : '', nameLink(n)]) : 'none');
  }

  function shipReason(code, j, blue) {
    const limits = deck.checklist.lands;
    const count = j.lands + (j.lands === 1 ? ' land' : ' lands');
    if (code === 'no-lands') return 'There is no land that makes mana by itself.';
    if (code === 'many-lands') return 'It has ' + count + '. The most to keep is ' + limits.max + '.';
    if (code === 'few-lands') {
      const skipped = j.checks.rock.filter((n) => (deck.checklist.not_for_one || []).includes(n));
      return 'It has ' + count + ' and fewer than ' + limits.rocks_for_one + ' mana rocks it can cast to make up for it. '
        + 'Keeping under ' + limits.min + ' lands needs them.'
        + (skipped.length ? ' ' + skipped.join(' and ') + ' does not count here.' : '');
    }
    if (code === 'all-lands') return 'All seven cards are lands.';
    if (code === 'no-blue') return 'There is no ' + blue + '.';
    return 'Every nonland card costs 7 or more.';
  }

  function openReason(j, blue) {
    const code = j.openReasons[0];
    if (code === 'weak-blue') {
      return 'The only ' + blue + ' is ' + Array.from(new Set(j.checks.blue)).join(' and ')
        + ', which cannot be relied on. Your call is not marked.';
    }
    if (code === 'uncast-source') {
      return 'The only ' + blue + ' is a rock this hand cannot cast yet. Your call is not marked.';
    }
    if (code === 'no-second') {
      return 'It has no ' + deck.checklist.second.label.toLowerCase() + ', which this deck also needs. Your call is not marked.';
    }
    if (code === 'start') {
      return 'It looks like a ship, but it holds a fast start. Work out the first two turns before you decide. '
        + 'Your call is not marked.';
    }
    if (code === 'shared-card') {
      return 'One card is filling two of the boxes, and a keep needs three different cards. Your call is not marked.';
    }
    return 'Your call is not marked.';
  }

  function checklist(hand, choice) {
    const j = Core.judgeHand(deck, hand);
    const list = deck.checklist;
    const blue = list.blue_label || 'Blue source';
    const low = blue.toLowerCase();
    const outcome = j.verdict === 'open' ? 'open' : j.verdict === choice ? 'right' : 'wrong';
    const title = j.verdict === 'open' ? 'The rule of thumb doesn\u2019t settle this one'
      : (outcome === 'right' ? 'Right: ' : 'Not this time: ') + 'the rule of thumb says ' + j.verdict;
    let why = openReason(j, low);
    if (j.verdict === 'ship') why = shipReason(j.shipReasons[0], j, low);
    else if (j.verdict === 'keep') {
      why = j.keepReasons[0] === 'start' ? j.startWhy : j.keepReasons[0] === 'core'
        ? 'It has a ' + low + ', a mana rock and a tutor or engine.'
        : 'It has a ' + low + ', and a combo piece with its tutor.';
    }
    const unique = (l) => Array.from(new Set(l));
    return verdict(outcome, title, [
      h('p', { class: 'reason' }, rich(why)),
      h('ul', { class: 'checks' },
        h('li', { class: 'fact' }, h('span', { class: 'check-label' }, 'Lands: '), String(j.lands)),
        checkRow(blue, unique(j.checks.blue)),
        list.second ? checkRow(list.second.label, unique(hand.filter((n) => list.second.names.includes(n)))) : null,
        checkRow('Mana rock', unique(j.checks.rock)),
        checkRow('Tutor', unique(j.checks.tutor)),
        checkRow('Engine', unique(j.checks.engine)),
        (list.combo || []).length ? checkRow('Combo piece', unique(j.checks.combo)) : null,
        (list.pairs || []).length ? h('li', { class: j.checks.pairs.length ? 'has' : 'lacks' },
          h('span', { class: 'check-label' }, 'Combo piece with its tutor: '),
          j.checks.pairs.length
            ? j.checks.pairs.map((p, i) => [i ? '; ' : '', nameLink(p.piece), ' with ', nameLink(p.tutor)])
            : 'none') : null),
      list.note ? h('p', { class: 'muted' }, rich(list.note)) : null,
    ]);
  }

  function renderRandom() {
    const s = state.random;
    show('question',
      h('div', { class: 'where' }, h('p', {}, 'Random seven from the deck \u00B7 not scheduled')),
      heading('Keep or ship?', 'ask'),
      h('div', { class: 'split' },
        h('div', {}, handCards(s.hand)),
        h('div', {}, handButtons(), s.answer ? checklist(s.hand, s.answer.choice) : null)),
      s.answer ? h('div', { class: 'nextbar' },
        button('Deal another', 'btn primary big', beginRandom, { id: 'next' })) : null);
  }

  /* ---------- summary ---------- */

  function itemLabel(id) {
    const item = Core.findItem(deck, id);
    if (item.drill === 'job') return nameLink(item.ref);
    if (item.drill === 'third') return h('span', {}, rich(item.data.question));
    return h('span', {}, 'Opening hand with ', item.data.cards.slice(0, 3).map((n, i) => [i ? ', ' : '', nameLink(n)]));
  }

  function renderSummary() {
    const s = state.session;
    const first = s.log.filter((l) => !l.retry);
    const missed = first.filter((l) => l.outcome === 'wrong');
    const open = first.filter((l) => l.outcome === 'open').length;
    const right = first.length - missed.length - open;
    show('summary',
      h('h1', { tabindex: '-1' }, right + ' of ' + first.length + ' right first time'),
      open ? h('p', {}, open + ' the guide doesn\u2019t settle.') : null,
      missed.length
        ? [h('h2', {}, 'These come back'),
          h('ul', { class: 'missed-list' }, missed.map((l) =>
            h('li', {}, h('span', { class: 'kind' }, drillName(Core.findItem(deck, l.id).drill)), itemLabel(l.id))))]
        : h('p', {}, 'No misses.'),
      button('Start 10 more', 'btn primary big', () => begin(s.drill), { id: 'again' }),
      button('Back to start', 'btn wide', goHome, { id: 'home' }));
  }

  /* ---------- engine map ---------- */

  // The plan of the deck, or one job of it when "focus" names a job.
  function openMap(focus) {
    mapFocus = { job: focus && focus.job, card: focus && focus.card, back: !!(focus && focus.back) };
    if (mapFocus.job) renderJob(jobs.get(mapFocus.job));
    else renderPlan();
    focusHeading();
  }

  function backToQuestion() {
    mapFocus = null;
    if (state.showing === 'random') renderRandom();
    else renderQuestion();
    if (active().answer) revealVerdict();
    else focusHeading();
  }

  const backBar = () => mapFocus.back ? h('div', { class: 'nextbar' },
    button('Back to the question', 'btn primary big', backToQuestion, { id: 'back' })) : null;

  const openJob = (id) => openMap({ job: id, back: mapFocus.back });

  function renderPlan() {
    show('map',
      h('h1', { tabindex: '-1' }, 'Engine map'),
      h('p', { class: 'muted' }, 'How the deck wins, from top to bottom. Tap a job to see why it matters and its cards.'),
      h('ol', { class: 'plan' }, deck.steps.map((step, i) =>
        h('li', { class: 'step' + (step.side ? ' side' : '') },
          h('span', { class: 'step-no', 'aria-hidden': 'true' }, step.side ? '+' : String(i + 1)),
          h('h2', {}, step.name),
          h('p', { class: 'step-what' }, rich(step.what, true)),
          h('div', { class: 'step-jobs' }, step.jobs.map((id) =>
            button(jobs.get(id).name, 'job', () => openJob(id), { id: 'job-' + id })))))),
      backBar());
  }

  // Which step a job belongs to, in words.
  function stepLine(jobId) {
    const at = deck.steps.findIndex((s) => s.jobs.includes(jobId));
    const step = deck.steps[at];
    return step.side ? step.name
      : 'Step ' + (at + 1) + ' of ' + deck.steps.filter((s) => !s.side).length + ': ' + step.name;
  }

  function renderJob(job) {
    const own = deck.cards.filter((c) => c.job === job.id).map((c) => c.name);
    const helpers = deck.cards.filter((c) => (c.also || []).includes(job.id)).map((c) => c.name);
    const links = (title, list) => list.length ? h('section', { class: 'links' },
      h('h2', {}, title),
      h('ul', {}, list.map(([id, reason]) => h('li', {},
        button(jobs.get(id).name, 'job', () => openJob(id)),
        h('p', {}, rich(reason)))))) : null;
    const section = (title, list) => list.length
      ? h('section', {}, h('h2', {}, title), strips(list, 'compact')) : null;
    show('map',
      button('See the whole plan', 'btn', () => {
        openMap({ back: mapFocus.back });
        const from = document.getElementById('job-' + job.id);
        from.focus({ preventScroll: true });
        from.scrollIntoView({ block: 'nearest' });
      }, { id: 'plan' }),
      h('div', { class: 'job-head' },
        h('p', { class: 'step-line' }, stepLine(job.id)),
        h('h1', { tabindex: '-1' }, job.name),
        h('p', {}, rich(job.what))),
      mapFocus.card ? h('section', {}, h('h2', {}, 'The card from your question'),
        h('ul', { class: 'strips compact' }, strip(mapFocus.card, ' hl'))) : null,
      links('Helped by', deck.jobs.filter((j) => job.id in j.feeds).map((j) => [j.id, j.feeds[job.id]])),
      links('Helps', Object.entries(job.feeds)),
      section('Cards with this job', own),
      section(own.length ? 'Cards that also do this' : 'Cards that do this', helpers),
      backBar());
  }

  /* ---------- start ---------- */

  document.getElementById('nav-home').addEventListener('click', () => { if (deck) goHome(); });
  document.getElementById('nav-map').addEventListener('click', () => {
    if (!deck) return;
    if (view === 'question') openMap({ back: true });
    else if (view === 'map' && mapFocus && mapFocus.back) openMap({ back: true });
    else openMap(null);
  });

  // Number keys pick an option.
  document.addEventListener('keydown', (e) => {
    if (dialog.open || view !== 'question' || e.ctrlKey || e.metaKey || e.altKey) return;
    if (!/^[1-9]$/.test(e.key) || !unanswered()) return;
    const options = app.querySelectorAll('[data-option]');
    const chosen = options[Number(e.key) - 1];
    if (chosen) { e.preventDefault(); chosen.click(); }
  });

  const slug = (deckKey) => deckKey.replace(/_/g, '-');
  const fromHash = () => index.find((d) => '#' + slug(d.key) === window.location.hash);

  function start(data) {
    deck = data;
    cards = Core.cardMap(deck);
    jobs = new Map(deck.jobs.map((j) => [j.id, j]));
    names = Array.from(cards.keys());
    key = PREFIX + deck.key;
    load();
    if (state.session) state.session = Core.restore(deck, state.session, rng);
    if (state.random) state.random = Core.restore(deck, state.random, rng);
    view = 'home';
    mapFocus = null;
    write(LAST_DECK, chosen);
    if (state.inSession && active()) renderCurrent();
    else renderHome();
  }

  function fetchJson(url) {
    return fetch(url).then((r) => {
      if (!r.ok) throw new Error('HTTP ' + r.status);
      return r.json();
    });
  }

  function loadFailed(url, e) {
    app.replaceChildren(
      h('h1', {}, 'The deck didn\u2019t load'),
      h('p', {}, 'Could not read ' + url + ' (' + e.message + ').'),
      h('p', {}, 'Open this folder through a web server, not as a file: python3 -m http.server -d code/trainer'));
  }

  // The deck arrived but the page could not start on it: saved data is the usual suspect.
  function startFailed(e) {
    const clear = () => {
      try {
        window.localStorage.removeItem(key);
      } catch (err) { /* nothing to clear */ }
      window.location.reload();
    };
    app.replaceChildren(
      h('h1', {}, 'The trainer didn\u2019t start'),
      h('p', {}, 'The deck loaded, but something went wrong (' + e.message + ').'),
      button('Clear this deck\u2019s saved progress and reload', 'btn danger', clear, { id: 'clear' }));
  }

  // The pictures are optional: without the file, or a sound one, every card is drawn as text.
  function fetchPictures(deckKey) {
    return fetchJson('images/' + deckKey + '.json').then((map) => {
      const sound = (files) => Array.isArray(files) && files.every((f) => /^data:image\/webp;base64,/.test(f));
      return Object.fromEntries(Object.entries(map || {}).filter(([, files]) => sound(files)));
    }).catch(() => ({}));
  }

  // Loads one deck file and shows it. The hash follows, so a reload stays on this deck.
  function openDeck(deckKey) {
    chosen = deckKey;
    deck = null;
    if (dialog.open) dialog.close();
    if (index.length > 1) {
      try {
        window.history.replaceState(null, '', '#' + slug(deckKey));
      } catch (e) { /* a sandboxed frame may refuse; the last deck is still remembered */ }
    }
    const url = 'decks/' + deckKey + '.json';
    app.replaceChildren(h('p', { class: 'muted' }, 'Loading the deck.'));
    pictures = {};
    // Pictures that come late are used from the next screen on.
    const drawn = fetchPictures(deckKey).then((found) => { if (chosen === deckKey) pictures = found; });
    const waited = new Promise((done) => { setTimeout(done, PICTURE_WAIT_MS); });
    Promise.all([fetchJson(url), Promise.race([drawn, waited])]).then(([data]) => {
      if (chosen !== deckKey) return;
      try {
        start(data);
      } catch (e) {
        startFailed(e);
      }
    }, (e) => { if (chosen === deckKey) loadFailed(url, e); });
  }

  window.addEventListener('hashchange', () => {
    const d = fromHash();
    if (d && d.key !== chosen) openDeck(d.key);
  });

  // The address decides which deck to open, then the last one used, then the first.
  fetchJson(INDEX_URL).then((list) => {
    index = list;
    const last = read(LAST_DECK);
    const found = fromHash() || index.find((d) => last && d.key === last.value) || index[0];
    openDeck(found.key);
  }).catch((e) => loadFailed(INDEX_URL, e));
})();
