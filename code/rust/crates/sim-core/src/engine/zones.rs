//! Zones: drawing, milling, tokens, permanents entering, leaving and dying, lands, discards
//! (engine.py's "zones" section, and enter / do_etb / etb_once / lands / discards from later in the file).

use crate::ai;
use crate::cardcode;
use crate::cards::Colors;
use crate::engine::hooks::{self, fire_trigger};
use crate::engine::life::{gain, lose_life};
use crate::engine::repl;
use crate::engine::stack::{flush_gy_shuffles, queue_triggers, queue_triggers_no_flush, trigger_window};
use crate::engine::values::*;
use crate::flow::Res;
use crate::hooks::{Call, Event, Sacrificed, TrigAct, Trigger};
use crate::ids::{CardId, PermId, PlayerId};
use crate::satsum::SatSum;
use crate::state::{CopyExc, DataKey, Game, PermData, StackKind, Val};
use crate::sym::Sym;
use crate::tag::Tag;

/// creature tokens per player; beyond this the board is lethal many times over and games crawl
pub const TOKEN_CAP: usize = 250;
/// undying / persist returns of one card in one turn; past that it stays dead. Only a guard against a loop with no
/// result that nobody can end (a mandatory one is a draw, CR 104.4b): a loop that does something is over long before
pub const RETURN_CAP: u32 = 1000;
pub const KEYSPELL: [Tag; 3] = [Tag::Rean, Tag::Tut, Tag::Yawg];
pub const TEFERIS_PROTECTION: &str = "Teferi's Protection";

fn is_keyspell(g: &Game, c: CardId) -> bool {
    KEYSPELL.iter().any(|&t| g.db.get(c).tag(t))
}

// ------------------------------------------------------------------ drawing
/// p draws n cards (step: the first is the draw step's own draw). Python's `draw`. A first card of the turn that a
/// static grant gave a miracle cost (Molecule Man) opens its cast window once the whole draw has finished.
pub fn draw(g: &mut Game, p: PlayerId, n: u32, step: bool) -> Res {
    let mut reveal = None;
    if let Err(e) = draw_cards(g, p, n, step, &mut reveal) {
        if reveal.is_some() {
            g.player_mut(p).miracle = None; // a stop mid-draw: the grant must not outlive the draw (`cost_of` reads {0})
        }
        return Err(e);
    }
    if let Some(c) = reveal {
        crate::impls::partials::miracle_window(g, p, c)?;
    }
    Ok(())
}

/// would an opponent take a draw of p's made outside the draw step (Notion Thief)?
pub(crate) fn draw_stolen(g: &Game, p: PlayerId) -> bool {
    !g.hooks.is_empty()
        && hooks::hooked(g, Event::StealDraw).into_iter().any(|(src, imp)| (imp.steal_draw.unwrap())(g, src, p))
}

fn draw_cards(g: &mut Game, p: PlayerId, n: u32, step: bool, reveal: &mut Option<CardId>) -> Res {
    for k in 0..n {
        if !g.player(p).alive {
            return Ok(());
        }
        let st = g.turn_stamp();
        if g.player(p).draw_st != Some(st) {
            let pl = g.player_mut(p);
            pl.draw_st = Some(st);
            pl.draw_n = 0;
            pl.drawn_cards.clear();
        }
        if g.player(p).draw_n >= 1
            && (g.opps(p).any(|q| has(g, q, Tag::Narset))
                || g.players.iter().any(|q| q.alive && has(g, q.id, Tag::Labyrinth)))
        {
            g.player_mut(p).stat("narset_denied", (n - k) as i64); // Narset / Spirit of the Labyrinth
            return Ok(());
        }
        let extra = !(step && k == 0);
        // from an empty library the player picks Laboratory Maniac's replacement over Notion Thief's (CR 616.1)
        if !g.hooks.is_empty() && extra && !(g.player(p).library.is_empty() && repl::labman(g, p)) {
            // Notion Thief: an opponent's extra draws are stolen (614.5: each replacement applies once per draw)
            let chain = g.thief_chain.clone();
            let thief = hooks::hooked(g, Event::StealDraw)
                .into_iter()
                .find(|(src, imp)| !chain.contains(src) && (imp.steal_draw.unwrap())(g, *src, p))
                .map(|x| x.0);
            if let Some(t) = thief {
                g.thief_chain.push(t);
                let r = draw(g, g.perm(t).owner, 1, false);
                g.thief_chain = chain;
                r?;
                continue;
            }
        }
        if g.player(p).library.is_empty() {
            let labman = repl::labman(g, p);
            if labman {
                return ai::win(g, p, "Laboratory Maniac", None);
            }
            g.player_mut(p).decked = true;
            return Ok(());
        }
        if !g.hooks.is_empty() && crate::impls::t0_anikthea::abundance_draw(g, p)? {
            continue; // Abundance: a land or a nonland card instead of the draw
        }
        if g.player(p).urabrask == Some(g.turn_stamp()) {
            // Urabrask, Heretic Praetor: exiled instead, playable this turn (no draw, so no draw triggers)
            let pl = g.player_mut(p);
            pl.urabrask = None;
            let c = pl.library.pop().unwrap();
            pl.hand.push(c);
            pl.impulse.push(c);
            pl.seen.insert(c);
            crate::glog!(g, "    {} exiles {} instead of drawing it (Urabrask)", g.player(p).name, g.db.get(c).name);
            continue;
        }
        if crate::impls::t45_prosper::uba_draw(g, p)? {
            continue; // Uba Mask: exiled instead of drawn
        }
        let pl = g.player_mut(p);
        pl.draw_n += 1;
        let ord = pl.draw_n; // this card's place in the turn, stamped as it is drawn: a draw trigger can draw again
        let c = pl.library.pop().unwrap();
        pl.hand.push(c);
        pl.drawn_cards.push(c);
        let first = pl.draw_n == 1;
        if first {
            pl.miracle = Some((st, c, None));
        }
        let new = pl.seen.insert(c); // --- ai-flow: new to the player (the flow stats)
        pl.stat("cards_drawn", 1);
        if first && let Some(cost) = crate::impls::partials::miracle_cost(g, p, c) {
            // Molecule Man: the grant is checked as the card is drawn; its cast window opens when the draw is done
            g.player_mut(p).miracle = Some((st, c, Some(cost)));
            *reveal = Some(c);
        }
        crate::gf_audit::draw(g, p, c); // --- ai-audit
        crate::t6stats::flow_draw(g, p, step && k == 0, new); // --- ai-flow
        for _ in 0..sources(g, p, Tag::Ironman).len() {
            if crate::human::is_human(g, p) {
                crate::human::triggers_t1::ironman_counter(g, p)?; // the person picks the creature
                continue;
            }
            // "put a +1/+1 counter on target creature": the AI picks the creature it values most (the Army before,
            // whatever else it had; the Army still wins a tie)
            // (our own creature with shroud or protection from Iron Man's colours is no legal target; hexproof is)
            let cols = find(g, p, Tag::Ironman).first().map_or(Colors::NONE, |&m| colors_of(g, m));
            let own: Vec<PermId> = g
                .player(p)
                .perms
                .iter()
                .copied()
                .filter(|&m| g.is_creature(m) && !g.perm(m).phased && !untargetable_by_its_controller(g, m, cols))
                .collect();
            if let Some(t) = max_by(&own, |m| pval(g, m) + if g.perm(m).army { 0.01 } else { 0.0 }) {
                repl::put_plus(g, t, 1);
            } else {
                // none of ours is a legal target (all have shroud or protection from blue: Akroma's Will) and the trigger
                // must target, so the counter can only help an opponent. Paying a ward is optional and buys nothing here:
                // the AI never pays one. It aims at a creature with a ward (the ward counters the ability, nothing is
                // put), else at the opposing creature worth least
                let theirs: Vec<PermId> = g
                    .opps(p)
                    .flat_map(|q| g.player(q).perms.iter().copied())
                    .filter(|&m| g.is_creature(m) && !untargetable(g, m) && !protected_from(g, m, cols))
                    .collect();
                let key = |m: PermId| -pval(g, m) + if crate::engine::ward::has_ward(g, m) { 1000.0 } else { 0.0 };
                if let Some(t) = max_by(&theirs, key) {
                    if crate::engine::ward::has_ward(g, t) {
                        crate::glog!(g, "    ward counters Iron Man's counter on {}", g.perm(t).name);
                    } else {
                        repl::put_plus(g, t, 1);
                    }
                }
            }
        }
        if g.dsl_on {
            crate::dsl::fire(g, "draw", crate::dsl::Fired { player: Some(p), ..Default::default() })?;
        }
        if !g.hooks.is_empty() {
            fire_trigger(g, Event::Draw, Call::Draw { p, ord })?;
        }
        if !g.player(p).emblems.is_empty() {
            cardcode::emblem_draw(g, p)?;
        }
        let opps: Vec<PlayerId> = g.opps(p).collect();
        for q in opps {
            for _ in 0..sources(g, q, Tag::SheoA).len() {
                lose_life(g, p, 2, Some(q), "drain", None)?; // Sheoldred, the Apocalypse: they lose 2
                let turns = g.player(q).turns;
                g.player_mut(q).milestone.entry("sheoldred").or_insert(turns); // the sheoldred deck's plan online
            }
            for _ in 0..sources(g, q, Tag::Tithe).len() {
                if cardcode::tithe_unpaid(g, p)? {
                    add_treasure(g, q, 1)?;
                }
            }
            if extra && has(g, q, Tag::Bowmasters) {
                let human = crate::human::is_human(g, q);
                for bm in find(g, q, Tag::Bowmasters) {
                    for _ in 0..1 + crate::engine::stack::extra_for(g, bm) {
                        amass(g, q, 1)?;
                        if human {
                            // practice mode: each Bowmasters, your target
                            crate::impls::noncombat_damage::dealing(g, Some(bm), |g| {
                                crate::human::choices::deal_damage_from(
                                    g,
                                    q,
                                    1,
                                    "Orcish Bowmasters",
                                    "triggers",
                                    Some(bm),
                                )
                            })?;
                        } else {
                            let ch = bowmasters_ping_pick(g, q, bm, p);
                            bowmasters_apply(g, q, bm, &ch)?;
                        }
                    }
                }
            }
        }
        for _ in 0..sources(g, p, Tag::SheoA).len() {
            gain(g, p, 2)?;
        }
    }
    Ok(())
}

/// card c goes to owner o's graveyard. A card that is put into a graveyard from anywhere has its replacement and its
/// trigger here: Blightsteel and Darksteel Colossus are revealed and shuffled into o's library instead (a replacement:
/// the card never arrives, CR 614), and the card that arrives (Kozilek, Butcher of Truth; Ulamog, the Infinite Gyre) queues
/// its "shuffles their graveyard into their library" trigger (`gy_arrival`: the mover flushes it). Used by milling,
/// discarding and countered spells; from the battlefield `to_zone_card` does the same.
pub fn put_in_gy(g: &mut Game, o: PlayerId, c: CardId) {
    crate::impls::snapcaster::forget(g, o, c); // a new object in the graveyard: no flashback from an earlier mark
    crate::impls::faces::leave_adventure(g, o, c);
    if crate::impls::karn_cards::shuffles_back(g, c) {
        shuffle_into_library(g, o, c);
    } else {
        g.player_mut(o).gy.push(c);
        gy_arrival(g, o, c, false);
    }
}

/// m carries a finality counter (`DataKey::Finality`, Noctis, Prince of Lucis): "if a permanent with a finality counter on it
/// would be put into a graveyard from the battlefield, exile it instead" (CR 122.1h). The counter is on the object, so it
/// stays through a copy effect and through Noctis leaving
pub fn finality(g: &Game, m: PermId) -> bool {
    g.perm(m).data.truthy(DataKey::Finality)
}

/// Does permanent `m` have the Colossus replacement ("if it would be put into a graveyard from anywhere, reveal it and
/// shuffle it into its owner's library instead") now? It is the permanent's own ability, so it is gone when the permanent
/// has lost all abilities (Kenrith's Transformation), and a token copy of a Colossus has it too.
fn colossus_replaced(g: &Game, m: PermId) -> bool {
    crate::engine::chars::abilities_on(g, m)
        && g.perm(m).cd.is_some_and(|c| crate::impls::karn_cards::shuffles_back(g, c))
}

/// `c` is revealed and shuffled into `o`'s library instead of going to a graveyard (a real shuffle: the order of the
/// library, and what `o` knew of its top, are gone)
fn shuffle_into_library(g: &mut Game, o: PlayerId, c: CardId) {
    crate::glog!(g, "    {} is revealed and shuffled into {}'s library instead", g.db.get(c).name, g.player(o).name);
    g.player_mut(o).library.push(c);
    crate::engine::tutors::shuffle_only(g, o);
}

/// Card `c` was just put into `owner`'s graveyard: a card that says "when this is put into a graveyard from anywhere,
/// its owner shuffles their graveyard into their library" (Kozilek, Butcher of Truth; Ulamog, the Infinite Gyre) queues
/// that trigger. The ability is the card's own, in the graveyard (not a leaves-the-battlefield ability, so it does not
/// look back at what the permanent was: a Metamorph that copied Kozilek is a Metamorph there), and its owner controls it
/// (CR 603.3a), whoever controlled the permanent. Hushbringer does not stop it: the card's trigger is not a "dies"
/// ability of a permanent (its ruling names this exception). A `token` (a copy of the card, briefly in the graveyard,
/// CR 111.7) is not a card, so Dauthi Voidwalker's replacement leaves it alone. It never flushes: it runs inside moves (a
/// mill of ten), and the mover flushes at its end (`flush_gy_shuffles`). Nothing is queued where the card would not reach
/// the graveyard: under Rest in Peace, or an opposing Dauthi Voidwalker (a card is exiled instead). Call it after the
/// unearth and Colossus replacements, before a token's early return and before the commander goes to the command zone
/// (CR 903.9a).
pub fn gy_arrival(g: &mut Game, owner: PlayerId, c: CardId, token: bool) {
    crate::impls::faces::leave_adventure(g, owner, c); // it left exile: its adventure may be cast again
    if !crate::impls::eldrazi_core::shuffles_gy(g, c) {
        return;
    }
    if repl::no_graveyard(g, owner) || (!token && crate::impls::eldrazi_core::dauthi_exiles(g, owner)) {
        return;
    }
    let mut t = Trigger::new(owner, None, TrigAct::GyShuffle { owner, c });
    t.name = Some(crate::sym::intern("its owner shuffles their graveyard into their library")); // the person's ordering menu
    queue_triggers_no_flush(g, vec![t]);
}

pub fn mill(g: &mut Game, p: PlayerId, n: usize) -> Res {
    if !g.hooks.is_empty() && n > 0 {
        let lib = &g.player(p).library;
        let top = &lib[lib.len().saturating_sub(n)..];
        // a card that is shuffled into the library instead (Colossus) never reaches the graveyard: it is not announced
        let cards: Vec<CardId> =
            top.iter().copied().filter(|&c| !crate::impls::karn_cards::shuffles_back(g, c)).collect();
        if !cards.is_empty() || cards.len() == top.len() {
            fire_trigger(g, Event::CardsToGy, Call::Cards { p, cards })?;
        }
    }
    // One instruction moves the top `n` cards together: the batch is taken (after the announcement, whose hooks may draw
    // or shuffle) before any of it is shuffled back.
    let at = g.player(p).library.len().saturating_sub(n);
    let batch: Vec<CardId> = g.player(p).library[at..].iter().rev().copied().collect();
    g.player_mut(p).library.truncate(at);
    let mut back = vec![];
    let mut milled = vec![]; // --- gycast: the cards that reached the graveyard together, for `gycast::order_batch`
    for c in batch {
        if crate::impls::karn_cards::shuffles_back(g, c) {
            back.push(c); // Blightsteel or Darksteel Colossus: shuffled into the library instead, below
            continue;
        }
        milled.push(c);
        g.player_mut(p).gy.push(c);
        crate::impls::snapcaster::forget(g, p, c);
        crate::impls::t12_brago_meren::note_gy(g, c); // --- Tiers 1/2 (brago-meren): Twilight Diviner's record
        gy_arrival(g, p, c, false);
        if is_keyspell(g, c) {
            let pl = g.player_mut(p);
            pl.stat("key_milled", 1);
            if !pl.milled_keys.contains(&c) {
                pl.milled_keys.push(c);
            }
        }
    }
    for c in back {
        put_in_gy(g, p, c);
    }
    crate::engine::gycast::order_batch(g, p, &milled)?; // --- gycast: the owner of a Bösium Strip puts the card they want on top
    flush_gy_shuffles(g) // a Kozilek milled with the rest shuffles once they have all moved
}

/// cards p surveils into the graveyard, from the library (not a discard, not a mill), in this order; returns the cards
/// that reached it (the ones `heard_in_gy` announces). Under Rest in Peace they are exiled instead: the graveyard event
/// never happens (CR 614.6), so nothing is heard. A Colossus is shuffled into the library instead and is not in the
/// list; a Kozilek or an Ulamog queues its trigger (`heard_in_gy` flushes it). (Flashback marks, `put_in_gy`: a ticket.)
pub fn surveil_bin(g: &mut Game, p: PlayerId, cards: &[CardId]) -> Vec<CardId> {
    if repl::no_graveyard(g, p) {
        for &c in cards {
            g.player_mut(p).exile.push(c);
        }
        return vec![];
    }
    let mut reached = vec![];
    for &c in cards {
        if crate::impls::karn_cards::shuffles_back(g, c) {
            put_in_gy(g, p, c);
            continue;
        }
        g.player_mut(p).gy.push(c);
        crate::impls::t12_brago_meren::note_gy(g, c); // --- Tiers 1/2 (brago-meren): Twilight Diviner's record
        gy_arrival(g, p, c, false);
        reached.push(c);
    }
    reached
}

/// cards that just reached p's graveyard from somewhere other than the battlefield: the arrival is heard
/// (`Event::CardsToGy`: Syr Konrad). Called once the mover has put everything else back (the library in order).
/// The triggers the arrivals queued (`gy_arrival`) go on the stack now.
pub fn heard_in_gy(g: &mut Game, p: PlayerId, cards: Vec<CardId>) -> Res {
    crate::engine::gycast::order_batch(g, p, &cards)?; // --- gycast: a surveil's cards arrived together
    if !g.hooks.is_empty() && !cards.is_empty() {
        fire_trigger(g, Event::CardsToGy, Call::Cards { p, cards })?;
    }
    flush_gy_shuffles(g)
}

/// amass n: put +1/+1 counters on p's Army, making a 0/0 Orc Army first if there is none
pub fn amass(g: &mut Game, p: PlayerId, n: i32) -> Res {
    let before = g.amassing;
    let r = amass_go(g, p, n);
    g.amassing = before;
    r
}

fn amass_go(g: &mut Game, p: PlayerId, n: i32) -> Res {
    let a = match army_of(g, p) {
        Some(a) => a,
        None => {
            let a = g.new_perm(p, None, "Orc Army", 0, 0);
            g.amassing = Some(a);
            let mimic = has(g, p, Tag::Mimic);
            let x = g.perm_mut(a);
            x.army = true;
            x.colors = Colors::from_letters("B");
            x.sick = true;
            x.on_bf = true;
            if mimic {
                x.plus += 1;
            }
            g.player_mut(p).perms.push(a);
            cardcode::kindred_enter(g, p, a)?; // Kindred Discovery: an Orc Army entered
            permanent_tokens_created(g, p, 1)?; // Mirkwood Bats: the Army is a token created
            crate::impls::self_mill::army_entered(g, p, a)?; // Liliana the Repentant: the Army is a creature entering
            a
        }
    };
    repl::put_plus(g, a, n); // the counters step: Mauhúr's one more, Hardened Scales, doublers
    Ok(())
}

// ------------------------------------------------------------------ tokens
/// default colour of a deck's tokens
pub fn token_color(key: &str) -> Colors {
    Colors::from_letters(match key {
        "najeela" | "galadriel" | "yshtola" => "W",
        "sauron" => "B",
        "alela" => "U",
        _ => "",
    })
}

/// What tokens to make (Python's `make_tokens` keyword arguments).
#[derive(Debug, Clone)]
pub struct Tokens {
    pub n: u32,
    pub pow: i32,
    pub tgh: Option<i32>,
    pub fly: bool,
    pub warrior: bool,
    pub attacking: bool,
    /// enter tapped (set before any hook sees the token)
    pub tapped: bool,
    pub lifelink: bool,
    pub sick: bool,
    pub dt: bool,
    pub color: Option<Colors>,
    pub types: Vec<Sym>,
    /// set on each token before its toughness is checked (a 0/0 Construct that grows with artifacts)
    pub data: PermData,
}

impl Tokens {
    pub fn new(n: u32, pow: i32) -> Tokens {
        Tokens {
            n,
            pow,
            tgh: None,
            fly: false,
            warrior: false,
            attacking: false,
            tapped: false,
            lifelink: false,
            sick: true,
            dt: false,
            color: None,
            types: vec![],
            data: PermData::default(),
        }
    }
}

/// the printed colours of the tokens a card's tag maker creates (Tag::Tokc: "WG"; "C": colourless). A card with none
/// recorded makes colourless ones
pub fn maker_colors(tags: &crate::cards::Tags) -> Option<Colors> {
    Some(Colors::from_letters(tags.str(Tag::Tokc).unwrap_or("")))
}

/// p creates tokens; returns the ones that stayed on the battlefield. Python's `make_tokens`.
pub fn make_tokens(g: &mut Game, p: PlayerId, mut spec: Tokens) -> Res<Vec<PermId>> {
    if (spec.data.truthy(DataKey::Artifact) || spec.types.contains(&"artifact"))
        && crate::impls::draconic_visitor::active(g, p)
    {
        return crate::impls::draconic_visitor::replace(g, p, spec.n);
    }
    let mut out = vec![];
    let mut n = repl::creature_tokens(g, p, spec.n); // the tokens step: doublers, Ojer Taq
    let have = g.player(p).perms.iter().filter(|&&m| g.perm(m).token).count();
    n = n.min(TOKEN_CAP.saturating_sub(have) as u32); // runaway token growth is already lethal
    if n == 0 {
        return Ok(out);
    }
    let (mut pw, mut tg, mut sick) = (spec.pow, spec.tgh, spec.sick);
    if has(g, p, Tag::Jinnie) && pw < 2 && !spec.attacking {
        (pw, tg, sick) = (2, Some(2), false); // Jinnie Fay: 2/2 Cats with haste instead
    }
    let angels = crate::impls::t0_zurgo::divine_visitation(g, p);
    if angels {
        // Divine Visitation: 4/4 white Angels with flying and vigilance instead
        (pw, tg) = (4, Some(4));
        spec.fly = true;
        spec.warrior = false;
        spec.lifelink = false;
        spec.dt = false;
        spec.color = Some(Colors::from_letters("W"));
        spec.types = vec!["angel"];
        spec.data = PermData::default();
    }
    let color = spec.color.unwrap_or_else(|| token_color(g.player(p).key));
    for _ in 0..n {
        let m = g.new_perm(p, None, "Token", pw, tg.unwrap_or(pw));
        let x = g.perm_mut(m);
        x.fly = spec.fly;
        x.warrior = spec.warrior;
        x.lifelink = spec.lifelink;
        x.sick = sick;
        x.dt = spec.dt;
        x.colors = color;
        x.ttypes = spec.types.clone();
        x.born_types = spec.types.clone();
        x.data = spec.data.clone();
        x.vig = angels;
        x.on_bf = true;
        g.enter_no += 1;
        g.perm_mut(m).born = g.enter_no;
        let x = g.perm_mut(m);
        if spec.attacking || spec.tapped {
            x.tapped = true;
        }
        g.player_mut(p).perms.push(m);
        g.bf_ver += 1; // token types are now on the battlefield: invalidate Coat of Arms before any P/T read
        if repl::enters_tapped(g, p, Some(m)) {
            g.perm_mut(m).tapped = true; // before the tokens' enter triggers
        }
        if etgh(g, m) <= 0 {
            die(g, m, "sba")?;
            continue;
        }
        out.push(m);
    }
    let k = out.len() as i32;
    // an opponent's Elesh Norn, or Hushbringer for creature tokens: what their entering would trigger does not
    let blank = hooks::enter_silenced(g, p, out.first().copied());
    note_tokens(g, p, k as u32);
    permanent_tokens_created(g, p, n)?; // Mirkwood Bats: n tokens created, even one that died as a state-based action
    crate::impls::t45_krenko::note_entered(g, p, &out); // --- Tiers 4/5 (krenko): Hobgoblin Bandit Lord
    if k > 0 && !g.no_fang {
        cardcode::chatterfang_squirrels(g, p, k)?;
    }
    if k > 0 && !blank {
        if has(g, p, Tag::Crusade) {
            let copies = 1 + hooks::enter_copies(g, p, Some(out[0])) as i32;
            let n = k * find(g, p, Tag::Crusade).len() as i32 * copies;
            repl::crusade_counters(g, p, n); // a placement for each creature and trigger: the counter effects apply
        }
        for _ in 0..sources(g, p, Tag::Warleader).len() {
            let copies = 1 + hooks::enter_copies(g, p, Some(out[0])) as i32;
            warleader(g, p, k as usize * copies.max(0) as usize)?;
        }
        if has(g, p, Tag::Wisp) && pw <= 2 {
            // I1: event copies and each listener's source extras add once.
            for w in find(g, p, Tag::Wisp) {
                for _ in 0..1 + hooks::enter_copies(g, p, Some(out[0])) as usize + crate::engine::stack::extra_for(g, w)
                {
                    let opps: Vec<_> = g.opps(p).collect();
                    for &q in &opps {
                        lose_life(g, q, k, Some(p), "drain", None)?;
                    }
                    gain(g, p, k)?;
                }
            }
        }
    }
    if k > 0 && !blank && has(g, p, Tag::Uprising) {
        // Garruk's Uprising: a card for each token with power 4 or more ("whenever a creature with power 4 or
        // greater you control enters" counts tokens; Titania's 5/3 Elementals)
        let big: Vec<_> = out.iter().copied().filter(|&m| epow(g, m) >= 4).collect();
        if let Some(&m) = big.first() {
            for _ in 0..sources(g, p, Tag::Uprising).len() {
                draw(g, p, big.len() as u32 * (1 + hooks::enter_copies(g, p, Some(m))), false)?;
            }
        }
    }
    if let Some(&m) = out.first() {
        shards_trigger(g, p, k, Some(m))?;
    }
    if g.dsl_on {
        for &x in &out {
            crate::dsl::fire(g, "etb", crate::dsl::Fired { perm: Some(x), owner: Some(p), ..Default::default() })?;
        }
    }
    if k > 0 && !g.hooks.is_empty() {
        // a person's "damage to any target" trigger of each token (Terror of the Peaks): asked once for the batch
        let batch = out.len() > 1 && crate::human::choices::batch_begin(g, p);
        // every hook's triggers for these tokens are put on the stack together, so one that resolves late (Trostani)
        // goes after the others (Emiel's counter) whichever hook was queued first
        g.resolving += 1;
        let r = fire_trigger(g, Event::TokensEnter, Call::Tokens { p, toks: out.clone() }); // Plumecreed Mentor
        g.resolving -= 1;
        crate::human::choices::batch_end(g, batch);
        r?;
    }
    // what Cathars' Crusade and Wildwood Scourge queued without flushing goes on the stack at the end of the creation
    if g.resolving == 0 && !g.trig_queue.is_empty() && !g.over {
        crate::engine::stack::flush_triggers(g)?;
    }
    Ok(out)
}

/// Aura Shards: whenever a creature enters under your control, destroy target artifact or enchantment
pub fn shards_trigger(g: &mut Game, p: PlayerId, k: i32, entering: Option<PermId>) -> Res {
    if k <= 0 || !has(g, p, Tag::Shards) || hooks::enter_silenced(g, p, entering) {
        return Ok(());
    }
    let reps = k * (1 + hooks::enter_copies(g, p, entering) as i32);
    if crate::human::is_human(g, p) {
        // practice mode: you may destroy one, your pick
        for _ in 0..reps {
            let tg: Vec<PermId> = g
                .players
                .iter()
                .filter(|q| q.alive)
                .flat_map(|q| q.perms.iter().copied())
                .filter(|&m| {
                    let x = g.perm(m);
                    let t = crate::engine::values::ptypes(g, m);
                    (t.has(crate::cards::Types::ARTIFACT) || t.has(crate::cards::Types::ENCHANTMENT))
                        && !x.phased
                        && !(x.owner != p && untargetable(g, m))
                })
                .collect();
            if tg.is_empty() {
                return Ok(());
            }
            let labels: Vec<String> =
                tg.iter().map(|&m| crate::human::legal::describe_target(g, p, crate::human::Target::Perm(m))).collect();
            let prompt = "Aura Shards: destroy target artifact or enchantment?";
            let Some(k2) = crate::human::choices::choose(g, p, "target", prompt, &labels, Some("none"), None)? else {
                return Ok(());
            };
            g.player_mut(p).stat("shards_kill", 1);
            crate::engine::removal::apply_removal(g, Some(p), tg[k2], "destroy", None)?;
            if g.over {
                return Ok(());
            }
        }
        return Ok(());
    }
    for _ in 0..reps {
        let tg: Vec<PermId> = g
            .opps(p)
            .flat_map(|q| g.player(q).perms.iter().copied())
            .filter(|&m| {
                let x = g.perm(m);
                let t = crate::engine::values::ptypes(g, m);
                (t.has(crate::cards::Types::ARTIFACT) || t.has(crate::cards::Types::ENCHANTMENT))
                    && !x.phased
                    && !untargetable(g, m)
                    && !indestructible(g, m)
            })
            .collect();
        let Some(best) = max_by(&tg, |m| pval(g, m)) else { return Ok(()) };
        if pval(g, best) < 1.0 {
            return Ok(());
        }
        g.player_mut(p).stat("shards_kill", 1);
        crate::engine::removal::apply_removal(g, Some(p), best, "destroy", None)?;
        if g.over {
            return Ok(());
        }
    }
    Ok(())
}

/// the first item with the highest key (Python's `max(xs, key=...)`)
pub fn max_by<T: Copy>(xs: &[T], key: impl Fn(T) -> f64) -> Option<T> {
    let mut best: Option<(T, f64)> = None;
    for &x in xs {
        let k = key(x);
        if best.is_none_or(|b| k > b.1) {
            best = Some((x, k));
        }
    }
    best.map(|b| b.0)
}

/// the first item with the lowest key (Python's `min(xs, key=...)`)
pub fn min_by<T: Copy>(xs: &[T], key: impl Fn(T) -> f64) -> Option<T> {
    let mut best: Option<(T, f64)> = None;
    for &x in xs {
        let k = key(x);
        if best.is_none_or(|b| k < b.1) {
            best = Some((x, k));
        }
    }
    best.map(|b| b.0)
}

/// a creature entered under p's control (as it enters: 0 toughness, Crusade, Warleader's Call, Wispdrinker ...)
pub fn creature_entered(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    if etgh(g, m) <= 0 && !g.perm(m).army {
        return die(g, m, "sba");
    }
    creature_entered_rest(g, p, m)
}

/// Warleader's Call: "it deals 1 damage to each opponent", once for each trigger
fn warleader(g: &mut Game, p: PlayerId, triggers: usize) -> Res {
    let Some(src) = find(g, p, Tag::Warleader).first().copied() else { return Ok(()) };
    for _ in 0..triggers {
        crate::impls::noncombat_damage::dealing(g, Some(src), |g| {
            for q in g.opps(p).collect::<Vec<_>>() {
                lose_life(g, q, 1, Some(p), "drain", Some(true))?;
            }
            Ok(())
        })?;
    }
    Ok(())
}

/// `creature_entered` without the 0-toughness death (`enter_together` does that after every entrant's events)
fn creature_entered_rest(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    if !hooks::enter_silenced(g, p, Some(m)) {
        if has(g, p, Tag::Crusade) {
            let n = find(g, p, Tag::Crusade).len() as i32 * (1 + hooks::enter_copies(g, p, Some(m)) as i32);
            repl::crusade_counters(g, p, n); // a placement for each creature and trigger: the counter effects apply
        }
        for _ in 0..sources(g, p, Tag::Warleader).len() {
            let copies = 1 + hooks::enter_copies(g, p, Some(m)) as i32;
            warleader(g, p, copies.max(0) as usize)?;
        }
        if has(g, p, Tag::Wisp) && epow(g, m) <= 2 {
            for w in find(g, p, Tag::Wisp).into_iter().filter(|&w| w != m) {
                for _ in 0..1 + hooks::enter_copies(g, p, Some(m)) as usize + crate::engine::stack::extra_for(g, w) {
                    let opps: Vec<_> = g.opps(p).collect();
                    for &q in &opps {
                        lose_life(g, q, 1, Some(p), "drain", None)?;
                    }
                    gain(g, p, 1)?;
                }
            }
        }
        for _ in 0..sources(g, p, Tag::Uprising).len() {
            if epow(g, m) >= 4 {
                draw(g, p, 1 + hooks::enter_copies(g, p, Some(m)), false)?;
            }
        }
    }
    shards_trigger(g, p, 1, Some(m))
}

// ------------------------------------------------------------------ leaving
/// Equipment and Auras of m's controller come off it
pub fn detach(g: &mut Game, m: PermId) {
    let owner = g.perm(m).owner;
    for e in g.player(owner).perms.clone() {
        if g.perm(e).attached == Some(m) {
            g.perm_mut(e).attached = None;
        }
    }
}

/// m leaves the battlefield (any way). Python's `leave`.
pub fn leave(g: &mut Game, m: PermId) -> Res {
    let p = g.perm(m).owner;
    let on = g.perm(m).on_bf;
    // a creature dying under Hushbringer causes no triggered ability (what it set up before, and a duration that ends, still do)
    let hushed = g.dying == Some(m) && g.is_creature(m) && repl::hushed(g);
    if on {
        if let Some(b) = g.cur_batch
            && !g.perm(m).neutered
            && !g.perm(m).phased
            && [Tag::Clamp, Tag::Mikaeus, Tag::Bartist, Tag::Drain].iter().any(|&t| card_tag(g, m, t))
        {
            g.batch_left.push((b, m)); // see `Game::batch_left`
        }
        crate::impls::vondam_elspeth::leaving(g, m); // Syr Vondam: his power as he leaves, and the wipe he leaves in
        crate::impls::noncombat_damage::note_leaving(g, m); // infect and lifelink, if it is still a source later
        crate::engine::stack::note_leaving(g, m);
    }
    if g.is_creature(m) && g.perm(m).plus > 0 && on && has(g, p, Tag::Ozolith) {
        let n = g.perm(m).plus;
        g.player_mut(p).ozolith_counters += n; // The Ozolith keeps the counters
    }
    if on {
        g.player_mut(p).perms.retain(|&x| x != m);
        g.player_mut(p).lands.retain(|&x| x != m); // (a land is listed there, a land creature token in both)
        g.perm_mut(m).on_bf = false;
        g.perm_mut(m).data.remove(DataKey::PhaseInWith);
        if !g.control_links.is_empty() {
            crate::engine::control::end_links(g);
        }
        if g.drain_loop.0.is_some() {
            crate::impls::t4::loop_opened(g, p);
        }
    }
    g.bf_ver += 1;
    g.player_mut(p).left_turn = Some(g.turn_stamp()); // revolt
    if !g.auras.is_empty() {
        cardcode::aura_fall(g, m)?; // before detach, which would unhook your own Auras from it
    }
    detach(g, m);
    if g.perm(m).data.truthy(DataKey::Bestow) {
        cardcode::bestow_fall(g, m)?;
    }
    if let Some(i) = g.hooks.iter().position(|&x| x == m) {
        g.hooks.remove(i);
        let imp = g.perm(m).cd.and_then(|c| g.registry.get(c).copied());
        if let Some(imp) = imp
            && imp.leaves.is_some()
            && (!g.perm(m).neutered || !hooks::leave_hook_is_trigger(&imp, Event::Leaves))
        {
            // a leave-caused trigger happens once more for each Teysa Karlov, Drivnod or Gandalf the White; a duration that
            // ends with the leaving ("until this leaves the battlefield") is not a trigger
            let trigger = hooks::leave_hook_is_trigger(&imp, Event::Leaves);
            let times = match (trigger, hushed) {
                (true, true) => 0,
                (true, false) => hooks::leave_trigger_times(g, p, m),
                (false, _) => 1,
            };
            let mut entries = vec![];
            for k in 0..times {
                if imp.runs_at_once(Event::Leaves) {
                    (imp.leaves.unwrap())(g, m, m)?; // an effect ending, or a trigger that has no window (Oblivion Ring)
                } else {
                    let act = TrigAct::Hook { event: Event::Leaves, call: Call::Leaves { m } };
                    entries.push(Trigger { repeat: k > 0, ..Trigger::new(p, Some(m), act) }); // "when it leaves"
                }
            }
            queue_triggers(g, entries)?;
        }
    }
    if on && !hushed {
        for s in crate::impls::t0_giada::sleuths_for(g, m) {
            let o = g.perm(s).owner;
            let act = TrigAct::Hook { event: Event::Leaves, call: Call::Leaves { m } };
            let entries = (0..hooks::leave_trigger_times(g, o, m))
                .map(|k| Trigger { repeat: k > 0, ..Trigger::new(o, Some(s), act.clone()) })
                .collect();
            queue_triggers(g, entries)?; // Angelic Sleuth: another permanent of yours with counters left
        }
    }
    if on && g.perm(m).token {
        crate::impls::karn_cards::ugin_token_left(g, m); // Ugin, the Ineffable: the Spirit's exiled card
        if !hushed {
            crate::impls::t0_zurgo::token_left(g, p, m)?; // t0-zurgo: Zurgo Stormrender, Twilight Drover
        }
    }
    if on {
        crate::impls::t0_anikthea::calix_link_left(g, m)?; // Calix's -3 link
        crate::impls::t12_brago_meren::creature_left(g, m)?; // --- Tiers 1/2 (brago-meren): Dour Port-Mage
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    Gy,
    Exile,
    Hand,
    /// into the library at a random position
    Lib,
    /// on top of the library
    Top,
}

/// a nontoken card that left goes to a zone of its owner's; a commander goes to the command zone
pub fn to_zone_card(g: &mut Game, m: PermId, zone: Zone) {
    to_zone_card_inner(g, m, zone, false);
}

/// `to_zone_card`; with `keep_cmd` a commander is left in the zone it was sent to instead of moving to the command zone
/// (CR 903.9a: the owner may put it there, and a card that returns on its own, as Flickerwisp's does, is left in exile)
fn to_zone_card_inner(g: &mut Game, m: PermId, zone: Zone, keep_cmd: bool) {
    // unearth: "if it would leave the battlefield, exile it instead of putting it anywhere else"
    let zone = if g.perm(m).data.truthy(DataKey::Unearth) { Zone::Exile } else { zone };
    // a finality counter: a permanent that would be put into a graveyard from the battlefield by any route that does not go
    // through `die` (a direct move) is exiled instead. A Colossus with a counter has two replacements (CR 616.1: its owner
    // chooses); the engine's fixed policy is the Colossus's, as in `die`: shuffled into the library, below
    let zone = if zone == Zone::Gy && finality(g, m) && !colossus_replaced(g, m) { Zone::Exile } else { zone };
    if zone == Zone::Exile {
        crate::impls::bulk_white::note_exile(g, m); // Ennis: cards were put into exile this turn
    }
    let x = g.perm(m);
    // Darksteel and Blightsteel Colossus: "if it would be put into a graveyard from anywhere, reveal it and shuffle it
    // into its owner's library instead" (judged on what the object was, `cd`: a copy of one has it too, unless it has lost
    // its abilities)
    let shuffled_back = zone == Zone::Gy && colossus_replaced(g, m);
    let zone = if shuffled_back { Zone::Lib } else { zone };
    if zone == Zone::Gy {
        // "put into a graveyard from anywhere" is the card's own ability, in the graveyard: it is the physical card that
        // arrives (a Metamorph that copied Kozilek is a Metamorph there), a token keeps what it copied (CR 111.7). A
        // commander goes on to the command zone below only after the trigger is queued (CR 903.9a)
        if let Some(ident) = if x.token { x.cd } else { x.phys.or(x.cd) } {
            gy_arrival(g, x.orig, ident, x.token);
        }
    }
    let x = g.perm(m);
    let faceless = x.token || x.cd.is_some_and(|c| g.db.get(c).tag(Tag::Tokpw));
    if shuffled_back && faceless {
        // a token Colossus is put into its owner's library instead and ceases to exist there: the library is still shuffled
        let owner = x.orig;
        crate::glog!(
            g,
            "    {} is revealed and shuffled into {}'s library instead",
            g.perm(m).name,
            g.player(owner).name
        );
        crate::engine::tutors::shuffle_only(g, owner);
        return;
    }
    let x = g.perm(m);
    if faceless {
        return; // a token with a card face (the Jace token) just ceases to exist
    }
    let owner = x.orig;
    // Decline the command-zone move when Marchesa is waiting to return this card from the graveyard.
    let keep_cmd = keep_cmd
        || (zone == Zone::Gy
            && !crate::engine::repl::no_graveyard(g, owner)
            && g.marchesa_due
                .iter()
                .any(|&(p, cd, o)| p == o && o == owner && Some(cd) == x.phys.or(x.cd) && g.player(p).alive));
    if let Some(cd) = x.phys {
        if !keep_cmd && g.player(owner).is_commander(cd) {
            g.player_mut(owner).set_cmd_zone(cd, true); // --- scion: Scion as a copy is still the commander
            return;
        }
        if shuffled_back {
            shuffle_into_library(g, owner, cd); // a copy of a Colossus: its own card is shuffled into the library
            return;
        }
        let pl = g.player_mut(owner);
        match zone {
            Zone::Exile => pl.exile.push(cd),
            Zone::Hand => pl.hand.push(cd),
            _ => pl.gy.push(cd),
        }
        return;
    }
    let cd = x.cd.unwrap();
    if !keep_cmd && g.player(owner).is_commander(cd) {
        if zone == Zone::Hand && crate::impls::cloud::cmd_stays_in_hand(g, owner) {
            g.player_mut(owner).hand.push(cd); // rule 903.9b: the owner may leave the commander in hand (no tax)
            return;
        }
        g.player_mut(owner).set_cmd_zone(cd, true);
        return;
    }
    match zone {
        Zone::Gy => g.player_mut(owner).gy.push(cd),
        Zone::Exile => g.player_mut(owner).exile.push(cd),
        Zone::Hand => g.player_mut(owner).hand.push(cd),
        Zone::Lib if shuffled_back => shuffle_into_library(g, owner, cd),
        Zone::Lib => {
            let n = g.player(owner).library.len() as u64;
            let i = g.rng.below(n + 1) as usize;
            g.player_mut(owner).library.insert(i, cd);
        }
        Zone::Top => g.player_mut(owner).library.push(cd),
    }
}

/// put n -1/-1 counters on creature m (none under Melira); true if they were put
pub fn minus_counter(g: &mut Game, m: PermId, n: i32) -> bool {
    if !repl::minus_ok(g, m) {
        return false; // Melira, Solemnity
    }
    g.perm_mut(m).plus -= n;
    true
}

/// A card that keeps dying the moment it returns (Kitchen Finks under Melira while an opponent's -X/-X effect leaves
/// it at 0 toughness) is a mandatory loop, a draw under the rules: the simulator lets it stay dead instead.
pub fn returns_left(g: &mut Game, cd: CardId) -> bool {
    let st = g.turn_stamp();
    if g.returns_turn != Some(st) {
        g.returns_turn = Some(st);
        g.returns.clear();
    }
    let k = g.returns.entry(cd).or_insert(0);
    if *k >= RETURN_CAP {
        return false;
    }
    *k += 1;
    true
}

/// Teferi's Protection: until your next turn your life total can't change and you have protection from everything;
/// all your permanents phase out (lands too: no mana until your untap step)
pub fn teferis_protection(g: &mut Game, p: PlayerId) {
    let pl = g.player_mut(p);
    pl.life_locked = true;
    pl.ring_prot = true;
    pl.mana.clear();
    let (perms, lands) = (pl.perms.clone(), pl.lands.clone());
    for m in perms {
        g.perm_mut(m).phased = true;
    }
    // (lands phase out too; they are left tapped as well, so nothing that only asks whether a land is untapped uses one)
    for l in lands {
        let x = g.perm_mut(l);
        x.phased = true;
        x.tapped = true;
    }
    if !g.control_links.is_empty() {
        crate::engine::control::end_links(g);
    }
    g.bf_ver += 1;
    crate::glog!(
        g,
        "    {} casts Teferi's Protection: life can't change, protection from everything, all phased out",
        g.player(p).name
    );
}

/// q casts Teferi's Protection from hand at instant speed, if it can; true if it resolved
pub fn cast_teferis_protection(g: &mut Game, q: PlayerId, imp: f64) -> Res<bool> {
    cast_teferis_protection_then(g, q, imp, &mut |_| Ok(()))
}

/// `cast_teferis_protection`, with `pre` run after the spell is cast (paid, exiled, its cast triggers on the stack) and before
/// anyone can respond: q holds priority and does something first (Near-Death Experience's line pays Necropotence's life
/// here, so the table answers the spell with q at 1 life). With a `pre` that does nothing this is the old function.
pub fn cast_teferis_protection_then(
    g: &mut Game,
    q: PlayerId,
    imp: f64,
    pre: &mut dyn FnMut(&mut Game) -> Res,
) -> Res<bool> {
    let Some(c) = g.db.id(TEFERIS_PROTECTION).filter(|c| g.player(q).hand.contains(c)) else { return Ok(false) };
    let d = g.db.get(c);
    let (gn, pips) = (d.generic, d.pips.to_string());
    if g.player(q).life_locked
        || silenced(g, q)
        || !crate::engine::cast::castable(g, q, c, "hand")
        || !crate::engine::mana::can_pay_cast(g, q, c, gn, &pips)
    {
        return Ok(false);
    }
    if !crate::engine::mana::pay_cast(g, q, c, gn, &pips)?.checked() {
        return Ok(false);
    }
    g.player_mut(q).hand.retain(|&x| x != c);
    let pl = g.player_mut(q);
    pl.spells_this_turn += 1;
    pl.stat("spells_cast", 1);
    pl.cast_names.insert(c);
    let spell = crate::engine::stack::cast_begin(g, q, c, "hand", crate::state::Ctx::default(), imp, vec![])?;
    pre(g)?;
    let Some((who, _)) = crate::engine::stack::cast_finish(g, q, spell)? else { return Ok(false) };
    g.player_mut(q).exile.push(c); // "Exile Teferi's Protection": its owner's exile, whoever took it
    teferis_protection(g, who); // (taken: its new controller is protected)
    g.player_mut(who).stat("protection_used", 1);
    Ok(who == q)
}

/// q is about to lose to damage or life loss: Teferi's Protection if it has it
pub fn last_chance(g: &mut Game, q: PlayerId) -> Res<bool> {
    if g.humans.get(q).is_some() {
        return Ok(g.player(q).life_locked); // practice mode: the person casts it themselves
    }
    Ok(g.player(q).life_locked
        || cast_teferis_protection(g, q, 9.0)?
        || crate::impls::t45_winota::flare_last_chance(g, q)? // --- Tiers 4/5 (winota): Flare of Fortitude
        || grace_last_chance(g, q)?) // --- card-models-3: Angel's Grace (can't lose this turn)
}

fn window_key(g: &Game, q: PlayerId) -> (PlayerId, crate::state::TurnStamp, u64, usize) {
    (q, g.turn_stamp(), g.bf_ver, g.player(q).hand.len())
}

/// person q was just given priority in a loop's window: with the board and their hand unchanged they passed it
pub fn note_passed(g: &mut Game, q: PlayerId) {
    let key = window_key(g, q);
    g.window_passed.push(key);
}

/// which groups of the running line's pieces (`Game::loop_groups`) p has on the battlefield
fn line_standing(g: &Game, p: PlayerId) -> Vec<bool> {
    let pl = g.player(p);
    g.loop_groups
        .iter()
        .map(|names| {
            pl.perms.iter().chain(&pl.lands).any(|&m| {
                let x = g.perm(m);
                x.on_bf && !x.phased && x.owner == p && x.cd.is_some_and(|c| names.contains(&&*g.db.get(c).name))
            })
        })
        .collect()
}

/// The window before a shortcut loop of p's takes q out, or takes q's permanents: a person gets priority to answer it,
/// the AI casts what saves it (`last_chance`). Then what the loop needs is read again: false, a piece of p's line left
/// (or the game ended) and the loop goes no further. Whether q can still lose is `still_dies`.
pub fn loop_window(g: &mut Game, p: PlayerId, q: PlayerId) -> Res<bool> {
    let before = line_standing(g, p);
    if g.humans.get(q).is_none() {
        last_chance(g, q)?;
    } else if !g.window_passed.contains(&window_key(g, q)) {
        crate::human::human::loop_priority(g, q)?;
        note_passed(g, q);
    }
    Ok(!g.over && g.player(p).alive && line_standing(g, p).iter().zip(&before).all(|(&now, &was)| now || !was))
}

/// losing to damage or life loss would still take q out: in the game, its life total can change, and nothing says it
/// can't lose (read after every loop window)
pub fn still_dies(g: &Game, q: PlayerId) -> bool {
    g.player(q).alive
        && !g.player(q).life_locked
        && !crate::impls::t0_giada::cant_lose(g, q)
        && !crate::impls::t6_stax::grace_active(g, q)
}

/// the window before an opponent wins outright ("you win the game"): q may cast Angel's Grace ("your opponents can't
/// win the game this turn"); a person holding it gets priority
pub fn grace_window(g: &mut Game, q: PlayerId) -> Res {
    if g.humans.get(q).is_some() {
        if crate::engine::values::hand_proper(g, q).iter().any(|&c| &*g.db.get(c).name == "Angel's Grace") {
            crate::human::human::loop_priority(g, q)?;
        }
        return Ok(());
    }
    grace_last_chance(g, q)?;
    Ok(())
}

/// Angel's Grace in force for q this turn, or cast now (a Tier 6 seat holding it with {W} open): q can't lose
fn grace_last_chance(g: &mut Game, q: PlayerId) -> Res<bool> {
    use crate::impls::t6_stax::grace_active;
    Ok(grace_active(g, q) || (crate::impls::t6_plans::is_t6(g, q) && crate::ai::t6_table::grace_save(g, q)?))
}

// ------------------------------------------------------------------ dying
/// m regenerated (CR 701.15a): tapped, its damage removed, and out of the combat it was in
pub(crate) fn regenerated(g: &mut Game, m: PermId) {
    g.perm_mut(m).tapped = true;
    crate::engine::life::unmark(g, m);
    g.out_of_combat.push(m);
    g.in_combat.retain(|&x| x != m);
    g.blocking.retain(|&x| x != m);
    g.block_pairs.retain(|x| x.0 != m); // (an attacker removed from combat is no longer blocked, CR 506.4c)
}

/// m dies (cause: 'destroy', 'sac', 'sba', 'combat' ...). Python's `die`.
pub fn die(g: &mut Game, m: PermId, cause: Sym) -> Res {
    let p = g.perm(m).owner;
    if !g.perm(m).on_bf {
        return Ok(());
    }
    if cause == "destroy" && indestructible(g, m) {
        return Ok(());
    }
    if cause == "sac" && no_sac(g, m) {
        return Ok(());
    }
    if cause == "sac" && g.is_creature(m) {
        g.player_mut(p).stat("creatures_sacrificed", 1);
    }
    if matches!(cause, "destroy" | "combat") && !g.auras.is_empty() && cardcode::umbra_save(g, m)? {
        crate::engine::life::unmark(g, m); // umbra armor: the Aura is destroyed instead, and the damage removed
        return Ok(());
    }
    // a shield already on it (CR 701.19): the destruction is replaced
    if matches!(cause, "destroy" | "combat")
        && !g.noregen
        && g.perm(m).data.get(DataKey::RegenShield) == Some(&Val::Stamp(g.turn_stamp()))
    {
        g.perm_mut(m).data.remove(DataKey::RegenShield);
        crate::glog!(g, "    {} regenerates", g.perm(m).name);
        regenerated(g, m);
        return Ok(());
    }
    // --- Tiers 4/5 (urza-yawgmoth): Welding Jar regenerates an artifact
    if matches!(cause, "destroy" | "combat") && !g.noregen && crate::impls::t45_urza_yawgmoth::welding_jar(g, m)? {
        regenerated(g, m);
        return Ok(());
    }
    let creature = g.is_creature(m);
    let token = g.perm(m).token;
    if matches!(cause, "destroy" | "combat")
        && creature
        && !token
        && !g.noregen
        && (cardcode::try_regenerate(g, m)? || cardcode::ezuri_regen(g, m)?)
    {
        regenerated(g, m);
        return Ok(());
    }
    if matches!(cause, "destroy" | "combat") && !g.noregen && cardcode::self_regen(g, m)? {
        regenerated(g, m);
        return Ok(());
    }
    if matches!(cause, "destroy" | "combat") && creature && g.player(p).regen_turn == Some(g.turn_stamp()) && !g.noregen
    {
        crate::glog!(g, "    {} regenerates", g.perm(m).name);
        regenerated(g, m);
        return Ok(());
    }
    // Darksteel and Blightsteel Colossus (CR 614): "if it would be put into a graveyard from anywhere, reveal it and shuffle it
    // into its owner's library instead". It is never put into a graveyard, so it does not die: no dies trigger, no
    // creature-to-graveyard event, no Tergrid, and Rest in Peace does not get to exile it (the owner chooses between two
    // replacements, CR 616.1; the engine applies this one). It does leave the battlefield, and a sacrifice is still a
    // sacrifice (CR 701.21a), so the leaves and sacrifice triggers happen.
    if colossus_replaced(g, m) {
        leave(g, m)?;
        to_zone_card(g, m, Zone::Gy); // swapped for the library there, and shuffled
        if cause == "sac" && !g.hooks.is_empty() {
            fire_trigger(g, Event::Sacrifice, Call::Sacrifice { p, what: Sacrificed::Perm(m) })?;
        }
        return Ok(());
    }
    // a finality counter (Noctis): the permanent is exiled instead of dying, so nothing sees it die (no dies trigger of its own or
    // of Grave Pact, Skullclamp, Syr Konrad, Hangarback Walker; no creature-to-graveyard event). It does leave the
    // battlefield, a sacrifice is still a sacrifice (CR 701.21a), and it is put into exile (the exile triggers). Placed after the
    // Colossus branch (that replacement shuffles it away instead) and before Rest in Peace (the same exile)
    let st = g.turn_stamp();
    if finality(g, m) || matches!(g.perm(m).data.get(DataKey::ExileIfDies), Some(Val::Stamp(s)) if *s == st) {
        leave(g, m)?;
        if !token {
            to_zone_card(g, m, Zone::Exile);
        }
        if cause == "sac" && !g.hooks.is_empty() {
            fire_trigger(g, Event::Sacrifice, Call::Sacrifice { p, what: Sacrificed::Perm(m) })?;
        }
        return exiled_from_bf(g, m, None);
    }
    let selfdies =
        g.perm(m).cd.and_then(|c| g.registry.get(c).copied()).filter(|i| i.self_dies.is_some() && !g.perm(m).neutered);
    if repl::no_graveyard(g, p) {
        leave(g, m)?; // Rest in Peace: exiled, so it never dies
        if !token {
            to_zone_card(g, m, Zone::Exile);
            crate::impls::t12_kaalia_sythis::exiled_instead(g, m); // --- Tiers 1/2 (kaalia-sythis): Valgavoth
        }
        return exiled_from_bf(g, m, None); // exiled, not dead: Soulherder, Syr Vondam
    }
    if creature {
        g.player_mut(p).creature_died = Some(g.turn_stamp()); // Essenceknit Scholar
        crate::impls::t12_brago_meren::note_died(g, m); // --- Tiers 1/2 (brago-meren): Twilight Diviner's record
        let st = g.turn_stamp();
        g.died_count = if g.died_count.0 == Some(st) { (Some(st), g.died_count.1 + 1) } else { (Some(st), 1) }; // Lagomos
    }
    if creature && repl::hushed(g) {
        // still a death (Python doesn't record it here): common.aura_fall returns Angelic Destiny for it
        let prev = g.dying.replace(m);
        let r = leave(g, m);
        g.dying = prev;
        r?;
        if !token {
            to_zone_card(g, m, Zone::Gy);
        } else if let Some(ident) = g.perm(m).cd {
            gy_arrival(g, g.perm(m).orig, ident, true); // a token copy of Kozilek: Hushbringer does not stop its trigger
        }
        return flush_gy_shuffles(g);
    }
    // Skullclamp: the ones on it, read before it leaves (leaving unattaches them), and the ones destroyed with it by the
    // same wipe
    let clamps: Vec<(PlayerId, PermId)> = if creature {
        let gone = g.batch_left.iter().filter(|x| Some(x.0) == g.cur_batch).map(|x| (g.perm(x.1).owner, x.1));
        g.players
            .iter()
            .flat_map(|q| q.perms.iter().map(|&e| (q.id, e)))
            .filter(|&(_, e)| {
                let x = g.perm(e);
                x.on_bf && !x.phased && !x.neutered
            })
            .chain(gone)
            .filter(|&(_, e)| g.perm(e).attached == Some(m) && card_tag(g, e, Tag::Clamp))
            .collect()
    } else {
        vec![]
    };
    // an earthbent land's card, and how many of it lie in its owner's graveyard before it goes there
    let in_gy = |g: &Game, (o, cd): (PlayerId, CardId)| g.player(o).gy.iter().filter(|&&c| c == cd).count();
    let bent = (!token && g.perm(m).data.truthy(DataKey::Earthbent)).then(|| (g.perm(m).orig, g.perm(m).real_card()));
    let lay_there = bent.map_or(0, |x| in_gy(g, x));
    let prev = g.dying.replace(m); // Auras that care how their creature left (Gift of Immortality)
    let r = leave(g, m);
    g.dying = prev;
    r?;
    if creature {
        g.died_turn = Some(g.turn_stamp()); // Barad-dûr
    }
    g.resolving += 1; // its dies triggers wait until the card is in the graveyard
    let r = die_triggers(g, m, p, cause, selfdies.is_some(), creature).and_then(|()| clamp_draws(g, m, &clamps));
    g.resolving -= 1;
    r?;
    // an earthbent land returns, unless its card never reached the graveyard (undying took it back first)
    if bent.is_some_and(|x| in_gy(g, x) > lay_there) {
        crate::engine::turn::earthbent_returns(g, m, Zone::Gy);
    }
    if g.resolving == 0 && !g.trig_queue.is_empty() && !g.over {
        crate::engine::stack::flush_triggers(g)?;
    }
    Ok(())
}

/// "Whenever equipped creature dies, draw two cards" (Skullclamp): `clamps` are the ones that were on m
fn clamp_draws(g: &mut Game, m: PermId, clamps: &[(PlayerId, PermId)]) -> Res {
    for &(q, e) in clamps {
        for _ in 0..dies_times(g, q, m) {
            if g.player(q).alive && trigger_window(g, q, Some(e), "draw two cards", None)? {
                draw(g, q, 2, false)?;
                g.player_mut(q).stat("clamp_draws", 2);
            }
        }
    }
    Ok(())
}

fn die_triggers(g: &mut Game, m: PermId, p: PlayerId, cause: Sym, selfdies: bool, creature: bool) -> Res {
    let token = g.perm(m).token;
    // Marchesa, Avacyn and Liesa return the card once whatever the number of times their trigger happens: the second
    // instance finds it already on its way back, so Teysa Karlov and Gandalf the White add nothing here
    if g.marchesa_on && creature && !token {
        cardcode::marchesa_dies(g, p, m)?;
    }
    if !g.t12_batch.is_empty() && creature && !token {
        crate::impls::t12_kaalia_sythis::batch_dies(g, p, m)?; // --- Tiers 1/2 (kaalia-sythis): Avacyn, Liesa
    }
    if g.dsl_on {
        let fired = crate::dsl::Fired { perm: Some(m), owner: Some(p), dying: Some(m), ..Default::default() };
        crate::dsl::fire(g, "dies", fired)?;
    }
    if !g.hooks.is_empty() {
        fire_trigger(g, Event::Dies, Call::Dies { m, cause })?;
        if cause == "sac" {
            fire_trigger(g, Event::Sacrifice, Call::Sacrifice { p, what: Sacrificed::Perm(m) })?;
        }
    }
    if creature && g.cur_batch.is_some() {
        crate::impls::vondam_elspeth::left_with(g, m, Some(cause))?; // Syr Vondam, if he left earlier in this wipe
    }
    if selfdies {
        let imp = g.registry.get(g.perm(m).cd.unwrap()).copied().unwrap();
        let n = if hooks::leave_hook_is_trigger(&imp, Event::SelfDies) {
            1 + repl::trigger_copies(g, p, "dies", Some(m))
        } else {
            1
        };
        for k in 0..n {
            if imp.runs_at_once(Event::SelfDies) {
                (imp.self_dies.unwrap())(g, m, m, cause)?;
            } else {
                let act = TrigAct::Hook { event: Event::SelfDies, call: Call::Dies { m, cause } };
                queue_triggers(g, vec![Trigger { repeat: k > 0, ..Trigger::new(p, Some(m), act) }])?;
            }
        }
    }
    if creature && !g.perm(m).neutered && g.perm(m).data.truthy(DataKey::JaxisCopy) {
        for k in 0..dies_times(g, p, m) {
            let mut t = Trigger::new(p, Some(m), TrigAct::JaxisDraw { p });
            t.repeat = k > 0;
            t.name = Some("draw a card (Jaxis's grant)");
            t.known = true;
            queue_triggers(g, vec![t])?;
        }
    }
    // death triggers of tagged cards
    for i in 0..g.players.len() {
        let q = PlayerId(i as u8);
        if !g.player(q).alive {
            continue;
        }
        for _ in 0..1 + repl::trigger_copies(g, q, "dies", Some(m)) {
            hand_tag_death(g, q, p, m, creature)?;
        }
    }
    // the engine's own "when this dies" triggers happen once more for each Teysa Karlov, Drivnod or Gandalf the White
    if creature && g.perm(m).data.get(DataKey::Rabid) == Some(&Val::Stamp(g.turn_stamp())) {
        for _ in 0..dies_times(g, p, m) {
            crate::impls::sephfs_cards::rabid_dies(g, g.perm(m).owner)?; // Rabid Attack: draw a card
        }
    }
    if creature && g.perm(m).data.truthy(DataKey::DemonGift) {
        for _ in 0..dies_times(g, p, m) {
            crate::impls::t45_edgar::demon_dies(g, m)?; // --- Tiers 4/5 (edgar): Clavileño's gift
        }
    }
    if creature && g.players.iter().any(|pl| pl.emblems.contains(&"seph")) {
        cardcode::emblem_dies(g)?; // Sephiroth, One-Winged Angel's emblem
    }
    if !g.perm(m).neutered && card_tag_str(g, m, Tag::Fill) == Some("stitcher") {
        for _ in 0..dies_times(g, p, m) {
            mill(g, p, 3)?;
        }
    }
    die_rest(g, m, p, cause, creature)?;
    // die_rest puts the card in the graveyard; the granted trigger must resolve after that move.
    if creature
        && !token
        && let Some(Val::Int(n)) = g.perm(m).data.get(DataKey::RivazExile).cloned()
    {
        let times = 1 + repl::trigger_copies(g, p, "dies", Some(m));
        for _ in 0..n {
            // one grant, once per time its trigger happens: the first is the original, the rest are repeats
            for k in 0..times {
                let t = Trigger { repeat: k > 0, ..Trigger::new(p, Some(m), TrigAct::RivazExile { m }) };
                queue_triggers(g, vec![t])?;
            }
        }
    }
    Ok(())
}

/// how many times a "when a creature dies" trigger of p's happens for m dying: once, and once more for each Teysa Karlov,
/// Drivnod or Gandalf the White of p's
fn dies_times(g: &Game, p: PlayerId, m: PermId) -> i32 {
    1 + repl::trigger_copies(g, p, "dies", Some(m)).max(0)
}

fn card_tag_str(g: &Game, m: PermId, t: Tag) -> Option<&str> {
    g.perm(m).cd.and_then(|c| g.db.get(c).tags.str(t))
}

fn hand_tag_death(g: &mut Game, q: PlayerId, p: PlayerId, m: PermId, creature: bool) -> Res {
    // how many of q's permanents with tag t see this death: the ones still on the battlefield, those that left at the
    // same time (`Game::batch_left`), and the dying creature itself ("this creature or another creature dies"), which
    // has already left by now (`leave` comes first), read as it last was: q's, with its abilities
    let seeing = |g: &Game, t: Tag| -> usize {
        let on_bf = find(g, q, t)
            .iter()
            .filter(|&&a| {
                a != m && !g.perm(a).neutered && !g.batch_entered.iter().any(|&(b, x)| Some(b) == g.cur_batch && x == a)
            })
            .count();
        let itself = p == q && card_tag(g, m, t) && !g.perm(m).neutered;
        let together = g
            .batch_left
            .iter()
            .filter(|&&(b, a)| Some(b) == g.cur_batch && a != m && g.perm(a).owner == q && card_tag(g, a, t))
            .count();
        on_bf + together + usize::from(itself)
    };
    // Blood Artist: "this creature or another creature dies": one drain per Artist you control (two drained once)
    let artists = if creature { seeing(g, Tag::Bartist) } else { 0 };
    for _ in 0..artists {
        let target = if crate::human::is_human(g, q) {
            crate::human::gaps_t2::pick_player(g, q, "Blood Artist", crate::cards::Colors::from_letters("B"))? // "target player": the person's pick, you included
        } else {
            // "target player": an opponent that can be targeted, else its own controller (lose 1, gain 1)
            let opps = crate::engine::choice::target_opps(g, q);
            let me = crate::engine::choice::player_legal(g, q, q, &|_, _| true).then_some(q);
            max_by(&opps, |o| threat(g, q, o)).or(me)
        };
        if let Some(t) = target {
            lose_life(g, t, 1, Some(q), "drain", None)?; // Blood Artist
            gain(g, q, 1)?;
        }
    }
    // Zulaport Cutthroat: "this creature or another creature you control dies, each opponent loses 1 life and you gain
    // 1 life": once per Zulaport (two drained once), and for its own death too (it had left before it was counted)
    let zulaports = if q == p && creature { seeing(g, Tag::Drain) } else { 0 };
    for _ in 0..zulaports {
        for o in g.opps(q).collect::<Vec<_>>() {
            lose_life(g, o, 1, Some(q), "drain", None)?;
        }
        gain(g, q, 1)?;
    }
    Ok(())
}

fn die_rest(g: &mut Game, m: PermId, p: PlayerId, cause: Sym, creature: bool) -> Res {
    if creature {
        for q in g.opps(p).collect::<Vec<_>>() {
            // each of their triggers happens once more per Teysa Karlov, Drivnod or Gandalf the White of theirs
            for src in sources(g, q, Tag::Wurmdrain) {
                let name = format!("{} loses 2 life", g.player(p).name);
                for _ in 0..dies_times(g, q, m) {
                    if trigger_window(g, q, Some(src), &name, None)? {
                        lose_life(g, p, 2, Some(q), "drain", None)?; // Massacre Wurm
                    }
                }
            }
            for h in find(g, q, Tag::Heir) {
                for _ in 0..dies_times(g, q, m) {
                    repl::put_plus(g, h, 1); // Sephiroth, Planet's Heir
                }
            }
        }
    }
    if !g.perm(m).neutered && card_tag(g, m, Tag::Wurmcoil) {
        for _ in 0..dies_times(g, p, m) {
            if !trigger_window(g, p, Some(m), "two 3/3 Wurms", Some(5.0))? {
                continue;
            }
            // Oracle: colorless Phyrexian Wurm *artifact* creature tokens (they count for Karn, Mirrorworks, a Construct)
            let mut art = PermData::default();
            art.set(DataKey::Artifact, Val::Bool(true));
            let wurm =
                Tokens { color: Some(Colors::NONE), types: vec!["phyrexian", "wurm"], data: art, ..Tokens::new(1, 3) };
            make_tokens(g, p, Tokens { dt: true, ..wurm.clone() })?;
            make_tokens(g, p, Tokens { lifelink: true, ..wurm })?;
        }
    }
    // What comes back from the graveyard (undying, persist, Mikaeus, Ghostform, Ferocity, Perigee Beckoner) returns the
    // card once: a second instance of the trigger finds it gone, so the trigger copiers add nothing below
    let x = g.perm(m).clone();
    if x.token {
        // a token that dies is briefly put into a graveyard (CR 111.7): a token copy of Kozilek shuffles its owner's graveyard
        if let Some(ident) = x.cd {
            gy_arrival(g, x.orig, ident, true);
        }
        return crate::impls::t45_urza_yawgmoth::pest_dies(g, &x); // --- Tiers 4/5 (urza-yawgmoth): Blight Mound
    }
    let cd = x.cd.unwrap();
    let db = g.db.clone();
    let d = db.get(cd);
    if d.bomb != 0 && x.orig == p && !g.player(p).removed_bombs.contains(&cd) {
        g.player_mut(p).removed_bombs.push(cd);
    }
    // undying and persist return the card under its owner's control, whoever controlled it as it died
    // undying from Mikaeus: it asks only that there is no +1/+1 counter now, however often the card has come back. A
    // Mikaeus destroyed by the same wipe still gave it
    let mikaeus = has(g, p, Tag::Mikaeus)
        || g.batch_left
            .iter()
            .any(|&(b, k)| Some(b) == g.cur_batch && k != m && g.perm(k).owner == p && card_tag(g, k, Tag::Mikaeus));
    if !x.neutered && mikaeus
        && d.creature
        && g.is_creature(m) // not a returned Enduring Tenacity / Vitality (an enchantment, `DataKey::NotCreature`)
        && !crate::engine::chars::is_human_creature(g, m)
        && !d.tag(Tag::Mikaeus)
        && x.plus <= 0
        && returns_left(g, cd)
        && trigger_window(g, p, Some(m), "undying", None)?
    {
        // a commander is still on its way to the graveyard here (`to_zone_card` puts it in the command zone below), so
        // the owner lets undying return it instead (Thraximundar under Mikaeus): it comes back a commander
        // (the card returns, not what it was a copy of)
        let n = enter(g, x.orig, x.real_card(), Enter { undying: true, ..Enter::default() })?;
        g.perm_mut(n).is_cmd = x.is_cmd;
        g.perm_mut(n).undying = true;
        g.player_mut(p).stat("undying", 1);
        return Ok(());
    }
    // (a commander with undying or persist may return this way too instead of going to the command zone, as under
    // Mikaeus: it comes back a commander)
    let (undying, persist) = (crate::engine::combat::kw(g, m, "undying"), crate::engine::combat::kw(g, m, "persist"));
    if (undying || persist) && !repl::no_graveyard(g, x.orig) && returns_left(g, cd) {
        if undying && x.plus <= 0 && trigger_window(g, p, Some(m), "undying", None)? {
            // back with a +1/+1 counter
            let n = enter(g, x.orig, x.real_card(), Enter { undying: true, ..Enter::default() })?;
            g.perm_mut(n).is_cmd = x.is_cmd;
            g.player_mut(p).stat("undying", 1);
            return Ok(());
        }
        if persist && x.plus >= 0 && trigger_window(g, p, Some(m), "persist", None)? {
            // back with a -1/-1 counter (none under Melira)
            let plus = if repl::melira(g, p) { 0 } else { -1 };
            let n = enter(g, x.orig, x.real_card(), Enter { plus, ..Enter::default() })?;
            g.perm_mut(n).is_cmd = x.is_cmd;
            g.player_mut(p).stat("persist", 1);
            return Ok(());
        }
    }
    let mut ghostform_moved = false;
    if let Some(Val::Player(q)) = x.data.get(DataKey::Ghostform).cloned()
        && g.player(q).alive
        && returns_left(g, cd)
        && !repl::no_graveyard(g, p)
    {
        to_zone_card_inner(g, m, Zone::Gy, true); // leave a commander here for Ghostform's return
        ghostform_moved = true;
        if crate::impls::sephfs_cards::ghostform_return(g, m, q)? {
            return Ok(());
        }
    }
    if x.data.truthy(DataKey::Ferocity)
        && returns_left(g, cd)
        && !repl::no_graveyard(g, p)
        && trigger_window(g, p, Some(m), "Ferocity of the Hunt: return it to the battlefield tapped", None)?
    {
        let n = enter(g, x.orig, x.real_card(), Enter::default())?;
        g.perm_mut(n).tapped = true;
        return Ok(());
    }
    if !x.eot_kw.is_empty() && crate::impls::sheoldred::returns_when_dies(g, &x, cause)? {
        return Ok(()); // Perigee Beckoner: it returns to the battlefield
    }
    if !ghostform_moved {
        let stays = creature && crate::impls::fix_shared::ojer_stays_to_return(g, m)?;
        to_zone_card_inner(g, m, Zone::Gy, stays);
    }
    if !g.hooks.is_empty() && creature {
        fire_trigger(g, Event::CreatureToGy, Call::Leaves { m })?; // Nim Deathmantle
    }
    if cause == "sac" {
        tergrid_steal(g, p, x.phys.unwrap_or(cd), x.orig)?;
    }
    if creature {
        cardcode::gy_dies(g, x.orig, m)?;
    }
    Ok(())
}

pub fn exile_perm(g: &mut Game, m: PermId) -> Res {
    exile_perm_inner(g, m, false)
}

/// `exile_perm`, but a commander stays in exile (CR 903.9a: the owner may leave it there): for an exile that returns the
/// card by itself (Flickerwisp's own commander, back at the end step; Eerie Interlude's `interlude_exile` does the same by hand)
pub fn exile_perm_keep_cmd(g: &mut Game, m: PermId) -> Res {
    exile_perm_inner(g, m, true)
}

fn exile_perm_inner(g: &mut Game, m: PermId, keep_cmd: bool) -> Res {
    let prev = g.exiling.replace(m); // Kaya's Ghostform sees the exile
    let r = leave(g, m);
    g.exiling = prev;
    r?;
    if let Some(Val::Player(q)) = g.perm(m).data.get(DataKey::Ghostform).cloned() {
        let mark = g.enter_no; // what entered after this was not on the battlefield when m left
        to_zone_card_inner(g, m, Zone::Exile, keep_cmd || g.player(q).alive);
        if crate::impls::sephfs_cards::ghostform_return(g, m, q)? {
            return exiled_from_bf_upto(g, m, Some(mark)); // it came back, but it was exiled first
        }
        return exiled_from_bf(g, m, None);
    }
    to_zone_card_inner(g, m, Zone::Exile, keep_cmd);
    exiled_from_bf(g, m, None)
}

/// m was put into exile from the battlefield (any way: an exile, a blink, a token that is gone for good, Rest in Peace's
/// "exiled instead of dying"): "whenever a creature is exiled" (Soulherder), "dies or is put into exile" (Syr Vondam).
/// Call it once, after `leave`, and after the exiled card is back for a blink (`back`: what it came back as), so the
/// triggers wait for its enters triggers as before. Leaves-the-battlefield abilities look back in time (CR 603.10a):
/// `back` and what entered with it never saw m leave, so they hear nothing. The permanent's own trigger
/// (`self_exiled`) is queued here, as `die_triggers` queues `self_dies`, since `leave` took it out of `g.hooks`.
pub fn exiled_from_bf(g: &mut Game, m: PermId, back: Option<PermId>) -> Res {
    exiled_from_bf_upto(g, m, back.map(|n| g.perm(n).born.saturating_sub(1)))
}

/// `exiled_from_bf`, with the bound given as the entry number (`Game::enter_no`) of the last object that was on the
/// battlefield when m left: only listeners born by then hear it (None: all of them)
fn exiled_from_bf_upto(g: &mut Game, m: PermId, last_born: Option<u32>) -> Res {
    if !g.hooks.is_empty() {
        hooks::fire_trigger_where(
            g,
            Event::ExiledFromBf,
            Call::Leaves { m },
            &|g, s| last_born.is_none_or(|b| g.perm(s).born <= b),
            false,
        )?;
    }
    if g.cur_batch.is_some() && g.is_creature(m) {
        crate::impls::vondam_elspeth::left_with(g, m, None)?; // Syr Vondam, if he left earlier in this wipe
    }
    let imp = g
        .perm(m)
        .cd
        .and_then(|c| g.registry.get(c).copied())
        .filter(|i| i.self_exiled.is_some() && !g.perm(m).neutered);
    if let Some(imp) = imp {
        let o = g.perm(m).owner;
        // put into exile from the battlefield: a leaving that is not a death
        let times = if hooks::leave_hook_is_trigger(&imp, Event::SelfExiled) {
            1 + hooks::total_trigger_copies(g, o, "leaves", Some(m)).max(0) as u32
        } else {
            1
        };
        let mut entries = vec![];
        for k in 0..times {
            if imp.runs_at_once(Event::SelfExiled) {
                (imp.self_exiled.unwrap())(g, m, m)?;
            } else {
                let act = TrigAct::Hook { event: Event::SelfExiled, call: Call::Leaves { m } };
                entries.push(Trigger { repeat: k > 0, ..Trigger::new(o, Some(m), act) });
            }
        }
        queue_triggers(g, entries)?;
    }
    if last_born.is_none() {
        crate::engine::turn::earthbent_returns(g, m, Zone::Exile); // (a blink has its card back already)
    }
    Ok(())
}

pub fn bounce(g: &mut Game, m: PermId) -> Res {
    let note = crate::impls::bulk_white::bounce_note(g, m); // Stormfront Riders sees creatures return to hand
    leave(g, m)?;
    to_zone_card(g, m, Zone::Hand);
    crate::impls::bulk_white::bounced(g, m, note)?;
    Ok(())
}

pub fn tuck(g: &mut Game, m: PermId) -> Res {
    leave(g, m)?;
    to_zone_card(g, m, Zone::Lib);
    Ok(())
}

// ------------------------------------------------------------------ entering
/// How a permanent enters (Python's `enter` keyword arguments).
#[derive(Debug, Clone, Copy)]
pub struct Enter {
    /// its owner, when another player controls it
    pub orig: Option<PlayerId>,
    pub sick: bool,
    pub was_cast: bool,
    pub rivaz_exile: u32,
    pub undying: bool,
    pub plus: i32,
    /// the copy exceptions of a token copy ("except it's a 0/1 white Illusion"); a clone's come from its `enter_copy`
    pub exc: Option<CopyExc>,
    /// it is a token from the start (a token copy): whatever takes it away on entering (an Aura with nothing to enchant)
    /// leaves no card behind
    pub token: bool,
    /// the X the permanent spell was cast with (or a copy of that spell has): kept on the permanent as `DataKey::CastX`,
    /// where its enter trigger reads it (The Meathook Massacre). 0 for a permanent that did not enter from a cast
    pub x: i32,
    /// it enters as a noncreature (Enduring Tenacity / Vitality's return): marked `DataKey::NotCreature` before any
    /// "a creature enters" trigger looks at it
    pub not_creature: bool,
    /// it enters with a finality counter (`DataKey::Finality`: Noctis, Prince of Lucis): if it would die it is exiled
    /// instead (`die`, `to_zone_card_inner`)
    pub finality: bool,
    /// its kicker was paid as it was cast (kept as `DataKey::Kicked`)
    pub kicked: bool,
    /// it was cast by escape (`DataKey::Escaped`, Uro): set before its enter trigger, which may resolve later or in a
    /// copy of the game
    pub escaped: bool,
}

impl Default for Enter {
    fn default() -> Enter {
        Enter {
            orig: None,
            sick: true,
            was_cast: false,
            rivaz_exile: 0,
            undying: false,
            plus: 0,
            exc: None,
            token: false,
            kicked: false,
            x: 0,
            not_creature: false,
            finality: false,
            escaped: false,
        }
    }
}

/// What the first step of an entry made: the permanent, before it is on the battlefield.
enum Made {
    /// Mox Diamond put onto the battlefield with no land card to discard: it went to the graveyard, and this stand-in
    /// (never on the battlefield) is what `enter` returns
    Gone(PermId),
    On(Entry),
}

/// An entry between its steps (`make_entry`, `place_entry`, `entry_events`): `cd` is the card it is (the copied card, for
/// a copy).
struct Entry {
    m: PermId,
    p: PlayerId,
    cd: CardId,
    from_gy: bool,
    has_dsl: bool,
    was_cast: bool,
    not_creature: bool,
    /// whether it enters tapped, when `enter_together` settled that before any entrant was placed (None: `place_entry` asks)
    tapped: Option<bool>,
}

/// Card cd enters the battlefield under p's control: its as-it-enters effects, then its enter triggers (on the
/// stack once the spell resolving has finished). Python's `enter`. Three steps: `make_entry` (the replacement effects: a
/// copy, counters), `place_entry` (it is on the battlefield) and `entry_events` (what it triggers); `enter_together` runs
/// each step for every card before the next, for cards that enter at the same time.
pub fn enter(g: &mut Game, p: PlayerId, cd: CardId, how: Enter) -> Res<PermId> {
    // a land card an effect brings back or puts in (a blink's return, Sun Titan) is listed in `Player::lands`, never here
    if g.db.get(cd).land && !how.token {
        return enter_land(g, p, cd, how);
    }
    // what a countering creature was cast to counter is this entry's alone, taken before anything else can enter
    let aim = g.aim_intent.take();
    let e = match make_entry(g, p, cd, how)? {
        Made::Gone(m) => return Ok(m),
        Made::On(e) => e,
    };
    place_entry(g, &e)?;
    if let Some(id) = aim {
        g.perm_mut(e.m).data.set(DataKey::CounterAim, Val::Int(id.into()));
    }
    entry_events(g, &e, false)?;
    held_triggers_go(g, e.m)
}

/// `cd` put on p's battlefield with no entry events: what the board would hold, for a question asked of a copy of the
/// game (`combos::line_threat`)
pub(crate) fn place_quietly(g: &mut Game, p: PlayerId, cd: CardId) -> Res {
    if let Made::On(e) = make_entry(g, p, cd, Enter { sick: false, ..Default::default() })? {
        place_entry(g, &e)?;
    }
    Ok(())
}

/// `enter` for a land card: by the lands' own path (`turn::land_put_in`), with the owner and the counters `how` names
fn enter_land(g: &mut Game, p: PlayerId, cd: CardId, how: Enter) -> Res<PermId> {
    g.tick()?;
    let owner = how.orig.filter(|&o| o != p);
    let l = crate::engine::turn::land_put_in(g, p, cd, crate::engine::turn::PutIn { tapped: false, owner })?;
    if g.perm(l).on_bf {
        let (_, undying, plus) = repl::enter_counters(g, p, l, None, how.plus);
        let x = g.perm_mut(l);
        if owner.is_some() {
            x.data.set(DataKey::EnteredUnder, Val::Player(p));
        }
        if how.finality {
            x.data.set(DataKey::Finality, Val::Bool(true));
        }
        if how.undying {
            (x.plus, x.undying) = (undying, true); // (Dryad Arbor under Mikaeus)
        }
        if how.plus != 0 {
            x.plus = plus;
        }
    }
    held_triggers_go(g, l)
}

/// The seats in APNAP order (CR 101.4): the active player, then each other seat in turn order; every seat in seat order
/// when no one is active.
pub fn apnap_players(g: &Game) -> Vec<PlayerId> {
    match g.active {
        Some(a) => std::iter::once(a).chain(g.after(a)).collect(),
        None => g.players.iter().map(|q| q.id).collect(),
    }
}

/// Cards enter the battlefield at the same moment (CR 603.6a: Exhume's returns, Living Death's): (the controller, the card,
/// how) for each. Every card is made first, in APNAP order of the controllers (CR 101.4; its replacement effects and
/// copies: none sees another entrant, CR 614.12, and whether it enters tapped is asked before any is placed),
/// then every one is placed on the battlefield (so each one's enters triggers see all the others, CR 603.2e), then the
/// enters events fire in APNAP order of the controllers, and last a creature with no toughness dies (the state-based
/// action, CR 704.5f, after every entrant's events). The triggers are held while it runs: at top level the state-based
/// actions are checked and the triggers go on the stack at the end (as `token_copy_of`), inside a spell or ability the
/// flush at its end does it. The permanents, in the order of `items`.
pub fn enter_together(g: &mut Game, items: &[(PlayerId, CardId, Enter)]) -> Res<Vec<PermId>> {
    let top = g.resolving == 0;
    g.resolving += 1;
    let r = (|| -> Res<Vec<PermId>> {
        // every choice and replacement is made in APNAP order of the controllers (CR 101.4), each controller's entrants in
        // the order given
        let seats = apnap_players(g);
        let mut order: Vec<usize> = (0..items.len()).collect();
        order.sort_by_key(|&i| seats.iter().position(|&q| q == items[i].0).unwrap_or(99));
        let mut made: Vec<Option<Made>> = items.iter().map(|_| None).collect();
        for &i in &order {
            let (p, cd, how) = items[i];
            made[i] = Some(make_entry(g, p, cd, how)?);
        }
        // whether each enters tapped is settled before any is placed: an entrant is no replacement effect for the others
        // (CR 614.12: the battlefield before the event, plus its own abilities)
        for &i in &order {
            if let Some(Made::On(e)) = &made[i] {
                let t = entry_taps(g, e);
                if let Some(Made::On(e)) = &mut made[i] {
                    e.tapped = Some(t);
                }
            }
        }
        for &i in &order {
            if let Some(Made::On(e)) = &made[i] {
                place_entry(g, e)?;
            }
        }
        for &i in &order {
            if let Some(Made::On(e)) = &made[i]
                && !g.over
            {
                entry_events(g, e, true)?;
            }
        }
        for &i in &order {
            if let Some(Made::On(e)) = &made[i]
                && g.perm(e.m).on_bf
                && g.db.get(e.cd).creature
                && !e.not_creature
                && etgh(g, e.m) <= 0
                && !g.perm(e.m).army
            {
                die(g, e.m, "sba")?;
            }
        }
        Ok(made
            .iter()
            .map(|mm| match mm {
                Some(Made::Gone(m)) => *m,
                Some(Made::On(e)) => e.m,
                None => unreachable!("every item was made"),
            })
            .collect())
    })();
    g.resolving -= 1;
    let ids = r?;
    if top {
        crate::engine::life::check_state(g)?;
        if !g.trig_queue.is_empty() && !g.over {
            crate::engine::stack::flush_triggers(g)?;
        }
    }
    Ok(ids)
}

/// `enter`'s first step: the replacement effects that make the permanent (Mox Diamond, "enters as a copy of ...",
/// counters, the copy's exceptions). It is not on the battlefield yet.
fn make_entry(g: &mut Game, p: PlayerId, cd: CardId, how: Enter) -> Res<Made> {
    g.tick()?;
    let from_gy = crate::impls::t12_brago_meren::from_gy(g, cd); // --- Tiers 1/2 (brago-meren): Twilight Diviner
    let mut cd = cd;
    if g.db.get(cd).tag(Tag::Moxd) && !how.was_cast {
        // Mox Diamond put onto the battlefield (Urza's Saga): the same replacement as when cast
        if !mox_discard(g, p)? {
            g.player_mut(p).gy.push(cd);
            crate::glog!(g, "    Mox Diamond goes to the graveyard (no land card discarded)");
            return Ok(Made::Gone(g.new_perm(p, Some(cd), "Token", 0, 0))); // never on the battlefield
        }
    }
    // "enters as a copy of ...": a replacement effect, applied as the permanent is created (no 0/0 stand-in, no
    // enters triggers of the clone itself: the copied card's are the ones that fire)
    let mut phys = None;
    let mut exc = how.exc;
    let copy = g.registry.get(cd).and_then(|i| i.enter_copy).and_then(|f| f(g, p, cd));
    if let Some(c) = copy {
        phys = Some(cd);
        cd = c.cd;
        exc = exc.or(Some(c.exc));
        // --- urdragon: the copied card may itself say "as this enters, you may have it become a copy" (Sculpting Steel
        // copying Cursed Mirror; a token copy of Cursed Mirror): that replacement applies too, in addition
        if phys != Some(cd) // (a Metamorph that chose to stay itself is not asked again)
            && let Some(c2) = g.registry.get(cd).and_then(|i| i.enter_copy).and_then(|f| f(g, p, cd))
        {
            cd = c2.cd;
            let (a, b) = (exc.unwrap_or_default(), c2.exc);
            exc = Some(CopyExc { haste: a.haste || b.haste, revert_to: b.revert_to.or(a.revert_to), ..a });
        }
    }
    // Containment Priest (614.1c, judged on the object as it would be there: a copy effect first)
    if !how.was_cast && !how.token && !how.not_creature && g.db.get(cd).creature && repl::contained(g) {
        let owner = how.orig.unwrap_or(p);
        let card = phys.unwrap_or(cd);
        if g.player(owner).is_commander(card) {
            g.player_mut(owner).set_cmd_zone(card, true);
        } else {
            g.player_mut(owner).exile.push(card);
        }
        crate::glog!(g, "    Containment Priest: {} is exiled instead of entering", g.db.get(card).name);
        return Ok(Made::Gone(g.new_perm(p, Some(cd), "Token", 0, 0))); // never on the battlefield
    }
    let m = g.new_perm(p, Some(cd), "Token", 0, 0);
    g.perm_mut(m).token = how.token;
    g.enter_no += 1;
    let d = g.db.get(cd);
    let (haste, has_dsl, loyalty) = (d.tag(Tag::Haste), d.has_dsl(), d.start_loyalty);
    let born = g.enter_no;
    // Spark Double's copy: an additional +1/+1 counter if it's a creature, an additional loyalty counter if it's a
    // planeswalker
    let spark = crate::impls::common::spark_bonus(g, phys);
    let (spark_plus, loyalty) = match loyalty {
        Some(l) => (0, Some(l + spark)),
        None => (if d.creature { spark } else { 0 }, None),
    };
    // only a spell has an X: the one that resolved, or a spell copy (a token); any other entry's is 0 (CR 107.3m)
    let x = if how.was_cast || how.token { how.x } else { 0 };
    let plus = how.plus + spark_plus + crate::impls::green_cards::enters_with(g, p, cd, how.was_cast, x) // Wildgrowth Archaic
        + crate::impls::karn_engines::hangar_counters(g, cd, how.was_cast, x) // Hangarback Walker: X counters
        + crate::impls::eldrazi_cast::defiler_counters(g, cd);
    // the enter step's counters (614.1c): Doubling Season doubles a planeswalker's loyalty (once: the old `etb` hook
    // in impls/t3.rs doubled it again), undying's counter and the counters it enters with; Scales, Vorinclex, Solemnity
    let (v_loy, v_undying, v_plus) = repl::enter_counters(g, p, m, loyalty, plus);
    let x = g.perm_mut(m);
    x.orig = how.orig.unwrap_or(p);
    if x.orig != p {
        x.data.set(DataKey::EnteredUnder, Val::Player(p));
    }
    x.sick = how.sick && !haste;
    x.phys = phys;
    x.born = born;
    if how.rivaz_exile > 0 {
        x.data.set(DataKey::RivazExile, Val::Int(how.rivaz_exile as i64));
    }
    if how.kicked {
        x.data.set(DataKey::Kicked, Val::Bool(true));
    }
    if how.x > 0 {
        x.data.set(DataKey::CastX, Val::Int(how.x as i64));
    }
    if how.not_creature {
        x.data.set(DataKey::NotCreature, Val::Bool(true));
    }
    if how.escaped {
        x.data.set(DataKey::Escaped, Val::Bool(true));
    }
    if how.finality {
        x.data.set(DataKey::Finality, Val::Bool(true)); // a counter on the object: it stays through a copy effect
    }
    if loyalty.is_some() {
        x.loyalty = Some(v_loy); // Doubling Season: twice the loyalty; Vorinclex
    }
    if how.undying {
        x.plus = v_undying; // returns with its +1/+1 counter (so it survives -X/-X effects)
        x.undying = true;
    }
    if plus != 0 {
        x.plus = v_plus; // enters with counters (persist: -1)
    }
    if let Some(e) = exc {
        x.exc = e;
        if let Some((pw, th)) = e.pt {
            (x.pow, x.tgh) = (pw, th);
        }
        x.fly |= e.fly;
        x.sick = x.sick && !e.haste;
        if let Some(s) = e.add_subtype.or(e.only_subtype) {
            x.ttypes.push(s);
        }
        if e.vanishing > 0 {
            x.data.set(DataKey::Vanish, crate::state::Val::Int(e.vanishing as i64)); // --- card-models-2
        }
        if e.blank {
            crate::impls::galadriel::make_blank(g, m, Some(())); // before anything of the card's sees it enter
        }
    }
    Ok(Made::On(Entry {
        m,
        p,
        cd,
        from_gy,
        has_dsl,
        was_cast: how.was_cast,
        not_creature: how.not_creature,
        tapped: None,
    }))
}

/// whether the entrant enters tapped, asked as if only it (and its own abilities) joined the battlefield (see `enter_together`)
fn entry_taps(g: &mut Game, e: &Entry) -> bool {
    let live = g.registry.get(e.cd).is_some_and(|i| i.live());
    g.perm_mut(e.m).on_bf = true;
    if live {
        g.hooks.push(e.m);
    }
    let t = repl::enters_tapped(g, e.p, Some(e.m));
    if live {
        g.hooks.pop();
    }
    g.perm_mut(e.m).on_bf = false;
    t
}

/// `enter`'s second step: the permanent is on the battlefield, tapped if a replacement says so, with its as-it-enters
/// choices made (naming a type) and the counters it entered with counted.
fn place_entry(g: &mut Game, e: &Entry) -> Res {
    let (m, p, cd) = (e.m, e.p, e.cd);
    g.perm_mut(m).on_bf = true;
    if e.has_dsl {
        g.dsl_on = true;
    }
    g.player_mut(p).perms.push(m);
    g.bf_ver += 1;
    if e.from_gy {
        crate::impls::t12_brago_meren::mark_from_gy(g, m); // --- Tiers 1/2 (brago-meren)
    }
    if g.registry.get(cd).is_some_and(|i| i.live()) {
        g.hooks.push(m);
    }
    // a replacement effect: it is already tapped as it enters, before any enters trigger sees it
    if e.tapped.unwrap_or_else(|| repl::enters_tapped(g, p, Some(m))) {
        g.perm_mut(m).tapped = true;
    }
    let entered = g.perm(m).plus; // the counters it entered with (the enter step's, undying's, Hangarback's X)
    if !g.perm(m).data.truthy(DataKey::Facedown) {
        cardcode::as_enters(g, p, m)?; // naming a creature type
    }
    if entered > 0 && g.perm(m).on_bf {
        repl::scourge_grows(g, m); // counters it enters with are counters put on it (CR 122.6): Wildwood Scourge
    }
    let st = g.turn_stamp();
    g.entered.retain(|e| e.0 == st);
    g.entered.push((st, m));
    crate::impls::t45_krenko::note_entered(g, p, &[m]); // --- Tiers 4/5 (krenko): Hobgoblin Bandit Lord
    Ok(())
}

/// `enter`'s third step: what the entry triggers (Hushbringer and Tidebinder, the creature's own enters effects, the
/// hooks that hear it). `together`: the 0-toughness death waits for `enter_together`'s last pass.
fn entry_events(g: &mut Game, e: &Entry, together: bool) -> Res {
    let (m, p, cd) = (e.m, e.p, e.cd);
    let creature = g.db.get(cd).creature && !e.not_creature;
    // (Hushbringer silences what the creature entering triggers, not how it enters: `enter_silenced`; there is no enters
    // trigger for Tishana's Tidebinder to counter then)
    let quiet = g.skip_etb || (creature && !repl::hushed(g) && cardcode::tidebinder_response(g, p, m)?);
    if quiet {
        // an enchantment's own enters hook still runs (it sets itself up)
        let d = g.db.get(cd);
        if let Some(imp) = g.registry.get(cd).copied()
            && g.perm(m).on_bf
            && ptypes(g, m).has(crate::cards::Types::ENCHANTMENT)
            && !d.creature
            && let Some(f) = imp.etb
        {
            f(g, m, p, m)?;
        }
        return Ok(());
    }
    if creature {
        if together {
            creature_entered_rest(g, p, m)?;
        } else {
            creature_entered(g, p, m)?;
        }
    }
    // (a copy of a face-down permanent has none of its card's abilities)
    if g.perm(m).on_bf && !g.perm(m).data.truthy(DataKey::Facedown) {
        do_etb(g, p, m)?;
    }
    if g.dsl_on && g.perm(m).on_bf {
        let fired = crate::dsl::Fired { perm: Some(m), owner: Some(p), was_cast: e.was_cast, ..Default::default() };
        crate::dsl::fire(g, "etb", fired)?;
    }
    if !g.hooks.is_empty() && g.perm(m).on_bf {
        g.last_cast_etb = e.was_cast;
        let r = fire_trigger(g, Event::Etb, Call::Etb { p, m });
        g.last_cast_etb = false;
        r?;
    }
    Ok(())
}

/// the end of an entry at top level: what it queued without flushing (Wildwood Scourge's trigger for counters it entered with,
/// or put by Cathars' Crusade) goes on the stack now (CR 603.3); inside a spell or ability the flush at its end does it
fn held_triggers_go(g: &mut Game, m: PermId) -> Res<PermId> {
    if g.resolving == 0 && !g.trig_queue.is_empty() && !g.over {
        crate::engine::stack::flush_triggers(g)?;
    }
    Ok(m)
}

/// Mox Diamond's replacement effect ("if this artifact would enter, you may discard a land card instead"): p discards a
/// land card from the hand as one discard event (the AI's land is the lowest `mox_discard_key`; a person picks one, or
/// none). True if a land was discarded, so the Mox enters; false (nothing discarded): no land card in the hand, or the
/// person declined, and the Mox goes to the graveyard.
pub fn mox_discard(g: &mut Game, p: PlayerId) -> Res<bool> {
    let lands: Vec<CardId> =
        crate::engine::values::hand_proper(g, p).into_iter().filter(|&c| g.db.get(c).land).collect();
    if lands.is_empty() {
        return Ok(false);
    }
    let pick = if crate::human::is_human(g, p) {
        crate::human::gix::mox_land(g, p, &lands)?
    } else {
        min_by(&lands, |c| mox_discard_key(g, p, c))
    };
    let Some(x) = pick else { return Ok(false) };
    discard_cards(g, p, &[x])?;
    Ok(true)
}

/// which land Mox Diamond discards (the lowest key): the one making the fewest colours, a tapped land first.
/// A Tier 6 player also keeps the only source of a colour its hand needs (a 2-land hand lost its Plains, g6) and the
/// lands that make two mana or do a job (Ancient Tomb, City of Traitors, Gaea's Cradle).
pub fn mox_discard_key(g: &Game, p: PlayerId, c: CardId) -> f64 {
    let t = &g.db.get(c).tags;
    let mine = t.str(Tag::C).unwrap_or("");
    let mut key = mine.chars().count() as f64 * 2.0 - if t.has(Tag::T) { 1.0 } else { 0.0 };
    if !crate::impls::t6_plans::is_t6(g, p) {
        return key;
    }
    if matches!(g.db.get(c).name.as_ref(), "Ancient Tomb" | "City of Traitors" | "Gaea's Cradle" | "Gemstone Caverns") {
        key += 20.0;
    }
    let pl = g.player(p);
    let others: Vec<CardId> = pl
        .hand
        .iter()
        .copied()
        .filter(|&x| x != c && g.db.get(x).land)
        .chain(pl.lands.iter().map(|&l| g.perm(l).card()))
        .collect();
    let covered = |ch: char| others.iter().any(|&o| g.db.get(o).tags.str(Tag::C).is_some_and(|s| s.contains(ch)));
    let needed = |ch: char| pl.hand.iter().any(|&x| !g.db.get(x).land && g.db.get(x).pips.contains(ch));
    for ch in mine.chars() {
        if !covered(ch) {
            key += if needed(ch) { 6.0 } else { 1.5 };
        }
    }
    key
}

/// a token that's a copy of card cd (Scute Swarm, Kiki-Jiki, Helm of the Host ...)
pub fn enter_token_copy(g: &mut Game, p: PlayerId, cd: CardId) -> Res<Option<PermId>> {
    enter_token_copy_inner(g, p, cd, Enter::default())
}

/// the token a copy of a permanent spell becomes: it keeps the spell's X (CR 707.10)
pub fn enter_token_copy_x(g: &mut Game, p: PlayerId, cd: CardId, x: i32) -> Res<Option<PermId>> {
    enter_token_copy_inner(g, p, cd, Enter { x, ..Enter::default() })
}

/// a copy of a permanent spell resolving: the token has that spell's X, and was kicked if it was (CR 707.10)
pub fn enter_spell_copy(g: &mut Game, p: PlayerId, cd: CardId, x: i32, kicked: bool) -> Res<Option<PermId>> {
    enter_token_copy_inner(g, p, cd, Enter { x, kicked, ..Enter::default() })
}

/// a token copy with exceptions ("except it's a 0/1 white Illusion", "it's an artifact in addition"): they apply as it
/// enters, so its own enters triggers see them
pub fn enter_token_copy_with(g: &mut Game, p: PlayerId, cd: CardId, exc: Option<CopyExc>) -> Res<Option<PermId>> {
    enter_token_copy_inner(g, p, cd, Enter { exc, ..Enter::default() })
}

/// the exceptions of a copy of permanent `src`: `exc`, and what a face-down permanent gives a copy (nothing of its card:
/// CR 707.2, 708.2). Every copy of a card-backed permanent takes its exceptions from here
pub fn copy_exc(g: &Game, src: PermId, exc: CopyExc) -> CopyExc {
    CopyExc { blank: exc.blank || g.perm(src).data.truthy(DataKey::Facedown), ..exc }
}

/// p creates a token that's a copy of card-backed permanent `src`'s card, with the exceptions `exc`
pub fn enter_copy_of(g: &mut Game, p: PlayerId, src: PermId, exc: Option<CopyExc>) -> Res<Option<PermId>> {
    let Some(cd) = g.perm(src).cd else { return Ok(None) };
    let exc = copy_exc(g, src, exc.unwrap_or_default());
    enter_token_copy_with(g, p, cd, (exc != CopyExc::default()).then_some(exc))
}

/// Data keys that define a token made by `make_tokens` (abilities or characteristics its creator gave it in `spec.data`,
/// CR 707.2): keywords and markers (`Kws`, `Manatok`, `Construct`, `WeirdToken`, `KujaWiz`), "legendary" (`Legendary`),
/// "is an artifact" (`Artifact`: how Hangarback Walker's Thopters, Urza's Constructs, Sai's Thopters and others are
/// artifacts without "artifact" in `ttypes`; copied only as `Val::Bool`, since a `Val::Stamp` is a this-turn effect on a
/// permanent), and the named-token flags (`Indestr`: Marit Lage and Kaldra, `Kaldra`, `MordDog`, `Voja`). Every other key is
/// treated as state (counters, marks, effects) and is never copied. A token-defining key that a new card stores in `data`
/// must be added here, or a copy of its token loses it. Limit: `Indestr` is also a one-shot grant on any permanent
/// (`rules.rs`, `partials.rs`), which a copy of that permanent would inherit.
pub const COPIABLE_TOKEN_DATA: [DataKey; 11] = [
    DataKey::Kws,
    DataKey::Manatok,
    DataKey::Construct,
    DataKey::WeirdToken,
    DataKey::KujaWiz,
    DataKey::Legendary,
    DataKey::Artifact,
    DataKey::Indestr,
    DataKey::Kaldra,
    DataKey::MordDog,
    DataKey::Voja,
];

/// p creates a token that's a copy of permanent `src` (CR 707.2-707.3), once for each token a doubler makes
/// (`repl::tokens`), and returns the tokens that stayed on the battlefield:
/// - a card-backed permanent: its card, with the copy exceptions it was itself made with (`exc`, a copiable value under
///   707.9b: a Helm of the Host token stays nonlegendary, a Cursed Mirror copy keeps "has haste") except `revert_to`, the
///   duration of the Mirror's own effect;
/// - a face-down permanent: a 2/2 colourless creature with no name, types or abilities (708.2);
/// - a token with no card record: the characteristics `make_tokens` gave it (name, base power and toughness, colours,
///   types, fly, deathtouch, lifelink, vigilance, warrior, army, noatk, and the `COPIABLE_TOKEN_DATA` keys).
///
/// Replacement effects of creating a token (614) apply to every branch alike, as they do in `make_tokens`: with Divine
/// Visitation out a creature token is a 4/4 white flying vigilance Angel instead, and with Jinnie Fay out a token whose
/// power is under 2 is a 2/2 with haste. Such a token is not a copy (nothing of the source is copied onto it); it is made
/// by `make_tokens` alone, which also applies the doublers.
///
/// Never copied: counters (`plus`, `DataKey::Counters`...), damage, tapped, sick (the token enters sick), attachments,
/// `eot_pt`/`eot_kw`, phasing, `neutered`, `temp`, `undying`, loyalty, and every other data key.
/// `marks` are set on each new token (the ones that stayed on the battlefield) before any of its triggers resolve and
/// before the state-based actions, whatever it turned out to be. (A hook that runs inside `enter` itself, Thassa's
/// Oracle's `at_once` enters, runs before the marks are set: nothing reads them there.)
/// At top level (`g.resolving == 0` on entry) the state-based actions are checked and only then are the queued triggers
/// flushed (704.3 before 603.3: the legend rule removes a legendary copy before its enters trigger resolves; the trigger
/// still resolves). Nested inside another resolution, it does neither: the outer resolution does both.
pub fn token_copy_of(g: &mut Game, p: PlayerId, src: PermId, marks: &[(DataKey, Val)]) -> Res<Vec<PermId>> {
    let top = g.resolving == 0;
    g.resolving += 1;
    let r = (|| -> Res<Vec<PermId>> {
        let x = g.perm(src).clone(); // last known information: src may have left in response
        let face_down = x.cd.is_some() && x.data.truthy(DataKey::Facedown);
        let creature = x.cd.is_none() || face_down || g.is_creature(src);
        let (base_pow, base_tgh) = match x.cd {
            _ if face_down => (2, 2),
            Some(cd) => (g.db.get(cd).pow, g.db.get(cd).tgh),
            None => (x.pow, x.tgh),
        };
        let replaced =
            (creature && crate::impls::t0_zurgo::divine_visitation(g, p)) || (has(g, p, Tag::Jinnie) && base_pow < 2);
        let made = if replaced {
            make_tokens(g, p, Tokens { tgh: Some(base_tgh), ..Tokens::new(1, base_pow) })? // not a copy
        } else if face_down || x.cd.is_none() {
            let mut spec = if face_down {
                Tokens { color: Some(Colors::NONE), ..Tokens::new(1, 2) }
            } else {
                Tokens {
                    fly: x.fly,
                    warrior: x.warrior,
                    lifelink: x.lifelink,
                    dt: x.dt,
                    color: Some(x.colors),
                    types: x.ttypes.clone(),
                    ..Tokens { tgh: Some(x.tgh), ..Tokens::new(1, x.pow) }
                }
            };
            if !face_down {
                for k in COPIABLE_TOKEN_DATA {
                    // an artifact stamp is an effect of this turn on the permanent, not what the token is
                    if let Some(v) = x.data.get(k).filter(|v| k != DataKey::Artifact || matches!(v, Val::Bool(_))) {
                        spec.data.set(k, v.clone());
                    }
                }
            }
            let made = make_tokens(g, p, spec)?; // doublers, TOKEN_CAP
            if !face_down {
                for &t in &made {
                    let y = g.perm_mut(t);
                    y.name = x.name;
                    y.born_types.clone_from(&x.born_types);
                    y.vig |= x.vig;
                    y.army = x.army;
                    y.noatk = x.noatk;
                }
            }
            made
        } else {
            let exc = CopyExc { revert_to: None, ..x.exc };
            let n = if creature { repl::creature_tokens(g, p, 1) } else { repl::tokens(g, p, 1) };
            let mut made = vec![];
            for _ in 0..n {
                let Some(t) = enter_token_copy_with(g, p, x.cd.unwrap(), (exc != CopyExc::default()).then_some(exc))?
                else {
                    break; // TOKEN_CAP
                };
                if g.perm(t).on_bf {
                    made.push(t);
                }
            }
            made
        };
        for &t in &made {
            for (k, v) in marks {
                g.perm_mut(t).data.set(*k, v.clone());
            }
        }
        Ok(made)
    })();
    g.resolving -= 1;
    let made = r?;
    if top {
        crate::engine::life::check_state(g)?;
        if !g.trig_queue.is_empty() && !g.over {
            crate::engine::stack::flush_triggers(g)?;
        }
    }
    Ok(made)
}

fn enter_token_copy_inner(g: &mut Game, p: PlayerId, cd: CardId, how: Enter) -> Res<Option<PermId>> {
    // a token copy of a land is a land (Flash Photography, Mirrorworks on an artifact land)
    if g.db.get(cd).land && !how.exc.is_some_and(|e| e.blank) {
        return crate::engine::turn::enter_token_land_copy(g, p, cd, how.exc.unwrap_or_default());
    }
    let have = g.player(p).perms.iter().filter(|&&m| g.perm(m).token).count();
    if have >= TOKEN_CAP {
        return Ok(None);
    }
    // --- Tiers 4/5 (urdragon): its enter triggers wait until it is a token ("another nontoken Dragon": Miirym)
    g.resolving += 1;
    let r = enter(g, p, cd, Enter { token: true, ..how });
    if let Ok(m) = r {
        g.perm_mut(m).token = true;
    }
    g.resolving -= 1;
    let m = r?;
    note_tokens(g, p, 1);
    permanent_tokens_created(g, p, 1)?; // Mirkwood Bats
    if g.resolving == 0 && !g.trig_queue.is_empty() && !g.over {
        crate::engine::stack::flush_triggers(g)?;
    }
    Ok(Some(m))
}

/// the tag-driven enter effects: as it enters (etb_static), then its triggered ones on the stack (etb_once)
pub fn do_etb(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    let cd = g.perm(m).cd.unwrap();
    if g.db.get(cd).has_dsl() {
        return Ok(()); // the ability language handles its abilities
    }
    etb_static(g, p, m)?; // as it enters, not triggered: an opponent's Elesh Norn leaves it alone
    // ("when this enters, if it was kicked": the trigger does not exist without the kicker, CR 603.4)
    let unkicked = kicked_only(g, cd).is_some() && g.perm(m).data.get(DataKey::Kicked).is_none();
    if hooks::enter_silenced(g, p, Some(m)) || !etb_triggers(g, cd) || unkicked {
        return Ok(());
    }
    let (name, imp) = etb_text(g, cd);
    let mut reps = 1;
    if !g.hooks.is_empty() {
        reps += repl::trigger_copies(g, p, "etb", Some(m)); // Panharmonicon, Elesh Norn
    }
    for k in 0..reps {
        if g.over {
            return Ok(());
        }
        let t = Trigger {
            name: Some(name),
            known: true,
            imp: Some(imp),
            repeat: k > 0,
            ..Trigger::new(p, Some(m), TrigAct::EtbOnce { p, m })
        };
        queue_triggers(g, vec![t])?;
    }
    Ok(())
}

/// the cards whose whole enters trigger is "if it was kicked", with the kicker's coloured pips
const KICKED_ENTERS: [(&str, &str); 1] = [("Kor Sanctifiers", "W")];

pub fn kicked_only(g: &Game, cd: CardId) -> Option<&'static str> {
    let name = &*g.db.get(cd).name;
    KICKED_ENTERS.iter().find(|x| x.0 == name).map(|x| x.1)
}

/// enters-the-battlefield tags that are triggered abilities (the rest: as it enters, or static)
pub const ETB_TRIGGER_TAGS: [Tag; 19] = [
    Tag::Chromemox,
    Tag::Recruit,
    Tag::Titan,
    Tag::Archon,
    Tag::Gray,
    Tag::Wurm,
    Tag::Rsd,
    Tag::Witness,
    Tag::Wall,
    Tag::Atraxa,
    Tag::Skate,
    Tag::Bowmasters,
    Tag::Heir,
    Tag::Suntitan,
    Tag::Dualcaster,
    Tag::Uprising,
    Tag::Tok,
    Tag::Tokbig,
    Tag::Endraze,
];
pub const ETB_SCRYFALL_TAGS: [Tag; 4] = [Tag::Tut, Tag::Treas, Tag::Drainetb, Tag::Edictetb];
/// removal kinds that are Auras locking the target down
pub const LOCK_KINDS: [&str; 5] = ["arrest", "pacify", "encrust", "kasmina", "coerce"];
/// removal kinds that are Auras changing what the enchanted permanent is (Kenrith's Transformation, Darksteel Mutation,
/// Song of the Dryads, Imprisoned in the Moon, Reprobation): static effects of the Aura, not enters triggers
pub const STATIC_AURA_KINDS: [&str; 5] = ["elk", "mutate", "forest", "moon", "coward"];

/// is a `rem` kind with `etb` a static effect of an Aura (all the lock and static Aura kinds are Auras; attached as
/// it resolves), not a triggered ability?
pub fn rem_is_static(kind: &str) -> bool {
    LOCK_KINDS.contains(&kind) || STATIC_AURA_KINDS.contains(&kind)
}

pub fn etb_triggers(g: &Game, cd: CardId) -> bool {
    let t = &g.db.get(cd).tags;
    if etb_other_effects(g, cd) {
        return true;
    }
    if let Some(r) = t.str(Tag::Rem)
        && t.has(Tag::Etb)
        && !rem_is_static(r)
    {
        return true;
    }
    false
}

/// the enters effects of a card that are not its removal (`Tag::Rem` with `Tag::Etb`): the tags of `etb_triggers` less
/// that clause. They are separate abilities (`etb_once` runs them), so they happen when the removal has no legal target
/// (CR 603.3d applies only to the targeted ability).
pub fn etb_other_effects(g: &Game, cd: CardId) -> bool {
    let d = g.db.get(cd);
    let t = &d.tags;
    if ETB_TRIGGER_TAGS.iter().any(|&k| t.has(k)) || matches!(t.str(Tag::Fill), Some("stitcher" | "wayfinder")) {
        return true;
    }
    if t.has(Tag::Draw) && !(d.instant || d.sorcery) {
        return true;
    }
    d.source_scryfall() && ETB_SCRYFALL_TAGS.iter().any(|&k| t.has(k))
}

/// what an enters trigger is called on the stack, and how much it matters
pub fn etb_text(g: &Game, cd: CardId) -> (Sym, f64) {
    let t = &g.db.get(cd).tags;
    if t.has(Tag::Rem) && t.has(Tag::Etb) && !t.str(Tag::Rem).is_some_and(rem_is_static) {
        return ("remove a permanent", 6.0);
    }
    for (k, v) in [
        (Tag::Archon, ("opponent sacrifices, discards, loses 3", 7.0)),
        (Tag::Gray, ("drain", 6.0)),
        (Tag::Wurm, ("destroy small creatures", 6.0)),
        (Tag::Heir, ("opponents' creatures get -2/-2", 6.0)),
        (Tag::Bowmasters, ("1 damage; amass 1", 5.0)),
        (Tag::Suntitan, ("return a permanent", 4.0)),
        (Tag::Titan, ("two 2/2 Zombies", 3.0)),
        (Tag::Atraxa, ("reveal ten", 5.0)),
        (Tag::Rsd, ("search your library", 4.0)),
        (Tag::Recruit, ("search your library", 4.0)),
    ] {
        if t.has(k) {
            return v;
        }
    }
    ("enters", 3.0)
}

/// what happens as it enters, or is true while it's out (not a triggered ability)
pub fn etb_static(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    let cd = g.perm(m).cd.unwrap();
    let t = g.db.get(cd).tags.clone();
    if t.has(Tag::Flute) {
        // Disruptor Flute: choose a card name
        if let Some((name, _)) = ai::flute_pick(g, p) {
            g.flutes.push((m, name));
            g.player_mut(p).stat("flute_named", 1);
            crate::glog!(g, "    Disruptor Flute names {}", g.db.get(name).name);
        }
    }
    if t.has(Tag::Prepare) {
        g.perm_mut(m).data.set(DataKey::Prepared, Val::Bool(true)); // its back-face spell can be cast as a copy
    }
    if let Some(r) = t.str(Tag::Rem)
        && t.has(Tag::Etb)
        && rem_is_static(r)
    {
        crate::engine::removal::etb_removal(g, p, m)?; // an Aura: attached as it resolves
    }
    if t.has(Tag::Mycoloth) {
        // devour 2: eat up to three tokens
        let toks: Vec<PermId> =
            g.player(p).perms.iter().copied().filter(|&x| g.perm(x).token && g.is_creature(x)).take(3).collect();
        for &x in &toks {
            die(g, x, "sac")?;
        }
        repl::put_plus(g, m, 2 * toks.len() as i32);
    }
    if t.has(Tag::Spider) {
        // Old Fat Spider: hexproof on your best creature (like Boots)
        let cr: Vec<PermId> =
            g.player(p).perms.iter().copied().filter(|&x| g.is_creature(x) && g.perm(x).cd.is_some()).collect();
        if let Some(b) = max_by(&cr, |x| if card_tag(g, x, Tag::Veyran) { 10.0 } else { 0.0 } + pval(g, x)) {
            g.perm_mut(m).attached = Some(b);
        }
    }
    Ok(())
}

/// the targeted effect of an `EtbOnce` trigger (the card's other tag effects are separate abilities, bundled in one item)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EtbTarget {
    /// Orcish Bowmasters: 1 damage to any target
    Bowmasters,
    /// a removal creature or artifact: "when this enters, destroy/exile/... target ..."
    Removal,
    /// Archon of Cruelty: "target opponent ..."
    Opponent,
    /// Eternal Witness, Archaeomancer, Sun Titan: "return target card from your graveyard ..."
    Grave,
}

/// the tags whose enters trigger returns a card from the graveyard
const GRAVE_TAGS: [Tag; 3] = [Tag::Witness, Tag::Wall, Tag::Suntitan];

/// may graveyard card `c` be the target of the return ability with tags `t`
fn grave_card_fits(g: &Game, t: &crate::cards::Tags, c: CardId) -> bool {
    let d = g.db.get(c);
    if t.has(Tag::Suntitan) {
        (d.perm || d.land) && d.cmc <= 3 // a permanent card with mana value 3 or less
    } else if t.has(Tag::Wall) {
        d.instant || d.sorcery
    } else {
        true
    }
}

/// the AI's card for the return ability with tags `t`, of those in p's graveyard
pub fn grave_pick(g: &Game, p: PlayerId, t: &crate::cards::Tags) -> Option<CardId> {
    if t.has(Tag::Suntitan) {
        let cs: Vec<CardId> = g.player(p).gy.iter().copied().filter(|&c| grave_card_fits(g, t, c)).collect();
        return max_by(&cs, |c| {
            let d = g.db.get(c);
            (d.creature as i32 as f64) * 1000.0 + d.pow as f64 * 10.0 + d.cmc as f64
        });
    }
    ai::regrow_pick(g, p, t.has(Tag::Wall))
}

/// the targets an attack trigger of tags names, chosen as it goes on the stack (CR 601.2c): the opponent (Archon of
/// Cruelty; the one attacked for the AI), the graveyard card (Sun Titan, Sauron the Necromancer)
pub fn attack_targets(
    g: &mut Game,
    p: PlayerId,
    d: PlayerId,
    t: &crate::cards::Tags,
) -> Res<(Option<PlayerId>, Option<CardId>)> {
    let person = crate::human::is_human(g, p);
    let black = crate::cards::Colors::from_letters("B");
    let face = match t.has(Tag::Archon) {
        true if person => crate::human::choices::target_opponent(g, p, "Archon of Cruelty attacks", black)?,
        true => Some(d)
            .filter(|&q| crate::engine::values::may_target_player(g, p, q, black))
            .or_else(|| crate::engine::values::target_opponents(g, p, black).first().copied()),
        false => None,
    };
    let card = if t.has(Tag::Suntitan) {
        sun_titan_target(g, p, t)?
    } else if t.has(Tag::Necromancer) {
        crate::impls::mine::necromancer_target(g, p)?
    } else {
        None
    };
    Ok((face, card))
}

/// the targeted tag of the card of `m`, if it has one this player can use
fn etb_target(g: &Game, p: PlayerId, m: PermId) -> Option<EtbTarget> {
    let cd = g.perm(m).cd?;
    let t = &g.db.get(cd).tags;
    if t.has(Tag::Bowmasters) && g.opps(p).next().is_some() {
        return Some(EtbTarget::Bowmasters);
    }
    if t.has(Tag::Archon) && g.opps(p).next().is_some() {
        return Some(EtbTarget::Opponent);
    }
    if GRAVE_TAGS.iter().any(|&k| t.has(k)) {
        return Some(EtbTarget::Grave);
    }
    match t.str(Tag::Rem) {
        Some(r) if t.has(Tag::Etb) && !rem_is_static(r) => Some(EtbTarget::Removal),
        _ => None,
    }
}

/// Orcish Bowmasters' AI pick: a creature of an opponent's that 1 damage kills and is worth 2 or more (the one worth
/// most), else the opponent who is the most threat. Pure.
fn bowmasters_pick(g: &Game, p: PlayerId, src: PermId) -> Option<crate::engine::choice::TrigChoice> {
    use crate::engine::choice::{Tgt, TrigChoice};
    // only a legal target of Bowmasters' damage is named
    let legal = crate::engine::choice::any_target(g, p, Some(src));
    let opps: Vec<PlayerId> = g.opps(p).collect();
    let x1: Vec<PermId> = opps
        .iter()
        .flat_map(|&q| g.player(q).perms.iter().copied())
        .filter(|&x| {
            g.is_creature(x)
                && etgh(g, x) <= 1
                && pval(g, x) >= 2.0
                && !untargetable(g, x)
                && legal.contains(&Tgt::Perm(x))
        })
        .collect();
    if let Some(b) = max_by(&x1, |x| pval(g, x)) {
        return Some(TrigChoice::of_perm(b));
    }
    let named: Vec<PlayerId> = opps.iter().copied().filter(|&q| legal.contains(&Tgt::Player(q))).collect();
    max_by(&named, |o| threat(g, p, o)).map(TrigChoice::of_player).or_else(|| opposing_perm_pick(g, p, &legal))
}

/// the AI's target for Bowmasters' 1 damage on an opponent's extra draw: an opponent's last point of life, else a key
/// creature it kills, else the player who drew
fn bowmasters_ping_pick(g: &Game, p: PlayerId, src: PermId, drew: PlayerId) -> crate::engine::choice::TrigChoice {
    use crate::engine::choice::{Tgt, TrigChoice};
    let legal = crate::engine::choice::any_target(g, p, Some(src));
    if let Some(o) = g.opps(p).find(|&o| g.player(o).life <= 1 && legal.contains(&Tgt::Player(o))) {
        return TrigChoice::of_player(o);
    }
    let dies: Vec<PermId> = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.iter().copied())
        .filter(|&x| {
            g.is_creature(x)
                && etgh(g, x) - crate::human::combos::marked(g, x) <= 1
                && !crate::engine::values::indestructible(g, x)
                && pval(g, x) >= 2.0
                && !untargetable(g, x)
                && legal.contains(&Tgt::Perm(x))
        })
        .collect();
    if let Some(b) = max_by(&dies, |x| pval(g, x)) {
        return TrigChoice::of_perm(b);
    }
    // the player who drew, else another opponent, else an opposing creature or planeswalker: only a legal target
    let players: Vec<PlayerId> =
        std::iter::once(drew).chain(g.opps(p)).filter(|&q| legal.contains(&Tgt::Player(q))).collect();
    match players.first() {
        Some(&q) => TrigChoice::of_player(q),
        None => opposing_perm_pick(g, p, &legal).unwrap_or_else(|| TrigChoice::of_player(p)),
    }
}

/// no opponent can be named: the legal creature or planeswalker of an opponent's that is worth most, never one of `p`'s own
/// (with none, nothing is named)
pub fn opposing_perm_pick(
    g: &Game,
    p: PlayerId,
    legal: &[crate::engine::choice::Tgt],
) -> Option<crate::engine::choice::TrigChoice> {
    use crate::engine::choice::{Tgt, TrigChoice};
    let ms: Vec<PermId> = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.iter().copied())
        .filter(|&m| {
            let walker = crate::engine::values::ptypes(g, m).has(crate::cards::Types::PLANESWALKER);
            (g.is_creature(m) || walker) && legal.contains(&Tgt::Perm(m))
        })
        .collect();
    max_by(&ms, |m| pval(g, m)).map(TrigChoice::of_perm)
}

/// the choose pass's answer for an `EtbOnce` trigger: whether it is put on the stack, and what it chose
pub struct EtbChoice {
    pub keep: bool,
    pub choice: Option<Box<crate::engine::choice::TrigChoice>>,
}

/// The choose pass for an enters trigger of tags (`stack::choose_pass`): the targeted tag chooses as the trigger goes on the
/// stack (CR 601.2c). A card with no targeted tag is kept as it is. With no legal choice (CR 603.3d) the trigger is not put
/// on the stack when the targeted tag is its only effect; otherwise the item stays, its other tag effects are separate
/// abilities, and the targeted one does nothing (it stores an empty choice, so it does not choose again as it resolves).
pub fn etb_once_choice(g: &mut Game, p: PlayerId, m: PermId) -> Res<EtbChoice> {
    let Some(kind) = etb_target(g, p, m) else { return Ok(EtbChoice { keep: true, choice: None }) };
    match etb_choose(g, p, m, kind)? {
        Some(c) => Ok(EtbChoice { keep: true, choice: Some(Box::new(c)) }),
        None => {
            let cd = g.perm(m).cd.unwrap();
            let other = kind == EtbTarget::Bowmasters || etb_other_effects(g, cd);
            Ok(EtbChoice { keep: other, choice: other.then(|| Box::new(crate::engine::choice::TrigChoice::none())) })
        }
    }
}

fn etb_choose(g: &mut Game, p: PlayerId, m: PermId, kind: EtbTarget) -> Res<Option<crate::engine::choice::TrigChoice>> {
    let who = if g.probe_audit.is_some() { format!("{} [enters]", g.perm(m).name) } else { String::new() };
    with_etb_spec_mut(g, p, m, kind, |g, spec, ai| spec.choose(g, p, ai, &who))
}

/// run `f` with the spec and the AI's pick of an enters trigger's targeted effect (the closures capture no borrow of `g`,
/// so `f` may take it mutably)
fn with_etb_spec_mut<R>(
    g: &mut Game,
    p: PlayerId,
    m: PermId,
    kind: EtbTarget,
    f: impl FnOnce(&mut Game, &crate::engine::choice::Spec, crate::engine::choice::AiPick) -> R,
) -> R {
    use crate::engine::choice::{self, Slot, Spec, Tgt, TrigChoice};
    let cd = g.perm(m).cd.unwrap();
    let label = format!("{} enters: choose a target", g.perm(m).name);
    match kind {
        EtbTarget::Opponent => {
            let ok = move |g: &Game, q: PlayerId| g.player(q).alive && choice::player_legal(g, p, q, &|_, _| true);
            let cands = move |g: &Game| -> Vec<Tgt> { g.opps(p).filter(|&q| ok(g, q)).map(Tgt::Player).collect() };
            let legal = move |g: &Game, t: Tgt| matches!(t, Tgt::Player(q) if q != p && ok(g, q));
            let slot = Slot::one("Archon of Cruelty: target opponent?", &cands, &legal);
            f(g, &Spec::single(&slot), &|g: &Game| {
                let opps: Vec<PlayerId> = g.opps(p).filter(|&q| ok(g, q)).collect();
                max_by(&opps, |o| threat(g, p, o)).map(TrigChoice::of_player)
            })
        }
        EtbTarget::Grave => {
            let t = g.db.get(cd).tags.clone();
            let what = format!("{} enters: choose a target card in your graveyard", g.perm(m).name);
            let cands = |g: &Game| -> Vec<Tgt> {
                let gy = g.player(p).gy.iter().copied().filter(|&c| grave_card_fits(g, &t, c));
                gy.map(|c| Tgt::Card(c, p)).collect()
            };
            let legal = |g: &Game, x: Tgt| matches!(x, Tgt::Card(c, o) if o == p && g.player(p).gy.contains(&c));
            let slot = Slot::up_to(1, &what, &cands, &legal); // ("you may")
            f(g, &Spec::single(&slot), &|g: &Game| {
                let pick =
                    |c| TrigChoice { targets: vec![(0, Tgt::Card(c, p))], had_targets: true, ..Default::default() };
                grave_pick(g, p, &t).map(pick)
            })
        }
        EtbTarget::Bowmasters => {
            let cands = |g: &Game| choice::any_target(g, p, Some(m));
            let legal = |g: &Game, t: Tgt| choice::any_target_legal(g, p, Some(m), t);
            let slot = Slot::one("Orcish Bowmasters: 1 damage to which target?", &cands, &legal);
            f(g, &Spec::single(&slot), &|g: &Game| bowmasters_pick(g, p, m))
        }
        EtbTarget::Removal => {
            // Venser: the spells on the stack too
            let returns = &*g.db.get(cd).name == crate::engine::stack::RETURNS_ON_ENTER;
            let spells = move |g: &Game| {
                let it = g.stack.iter().rev().filter(move |x| returns && !x.countered && x.kind == StackKind::Spell);
                it.filter(|x| x.card.is_some()).map(|x| (x.id, x.controller, x.imp)).collect::<Vec<_>>()
            };
            let cands = move |g: &Game| -> Vec<Tgt> {
                let perms = crate::engine::removal::etb_removal_cands(g, p, m, cd).into_iter().map(Tgt::Perm);
                spells(g).into_iter().map(|x| Tgt::Item(x.0)).chain(perms).collect()
            };
            let legal = move |g: &Game, t: Tgt| cands(g).contains(&t);
            // (a person is offered "none" only where the card says so, CR 603.3d; the AI takes none when nothing is
            // worth it either way)
            let may = !crate::human::is_human(g, p) || crate::engine::removal::etb_target_optional(g, cd);
            let slot = if may { Slot::up_to(1, &label, &cands, &legal) } else { Slot::one(&label, &cands, &legal) };
            let ai = move |g: &Game| -> Option<TrigChoice> {
                // the spell it was cast to answer; else a permanent worth it; else an opponent's spell
                let item = |id| TrigChoice { targets: vec![(0, Tgt::Item(id))], ..TrigChoice::default() };
                let theirs = spells(g).into_iter().filter(|x| x.1 != p);
                if let Some(id) = crate::engine::stack::counter_aim(g, m)
                    && theirs.clone().any(|x| x.0 == id)
                {
                    return Some(item(id));
                }
                crate::engine::removal::etb_removal_ai(g, p, cd)
                    .map(TrigChoice::of_perm)
                    .or_else(|| theirs.max_by(|a, b| a.2.total_cmp(&b.2)).map(|x| item(x.0)))
                    .or_else(|| crate::engine::removal::etb_forced_target(g, p, m, cd).map(TrigChoice::of_perm))
            };
            f(g, &Spec::single(&slot), &ai)
        }
    }
}

/// the choice of an enters trigger's targeted effect as it resolves: the one made as it went on the stack, or (the first
/// trigger on the no-response path, which has no choose pass) one made now; each target is checked again (CR 608.2b).
/// None: nothing to do (no legal choice, or every target is gone).
fn etb_take_choice(
    g: &mut Game,
    p: PlayerId,
    m: PermId,
    kind: EtbTarget,
    stored: Option<Box<crate::engine::choice::TrigChoice>>,
) -> Res<Option<crate::engine::choice::TrigChoice>> {
    let who = if g.probe_audit.is_some() { format!("{} [enters]", g.perm(m).name) } else { String::new() };
    with_etb_spec_mut(g, p, m, kind, |g, spec, ai| {
        let mut ch = match stored {
            Some(c) => *c,
            None => match spec.choose(g, p, ai, &who)? {
                Some(c) => c,
                None => return Ok(None),
            },
        };
        if ch.targets.is_empty() && !ch.had_targets {
            return Ok(None); // it chose nothing as it went on the stack: no legal choice
        }
        if !spec.recheck(g, &mut ch) {
            crate::glog!(g, "    {}: its target is gone; the damage or removal does nothing", g.perm(m).name);
            if let Some(a) = g.probe_audit.as_mut() {
                a.fizzled += 1;
            }
            return Ok(None);
        }
        Ok(Some(ch))
    })
}

/// Orcish Bowmasters' damage to its chosen target (a person's: the damage, lifelink and the planeswalker's loyalty as for
/// any damage; the AI's: a creature it kills outright after paying ward, or the opponent's life)
fn bowmasters_apply(g: &mut Game, p: PlayerId, m: PermId, ch: &crate::engine::choice::TrigChoice) -> Res {
    use crate::engine::choice::Tgt;
    let Some(t) = ch.targets.first().map(|x| x.1) else { return Ok(()) };
    if crate::human::is_human(g, p) {
        let by = crate::human::choices::by(g, Some(m));
        let target = match t {
            Tgt::Perm(x) => crate::human::Target::Perm(x),
            Tgt::Player(q) => crate::human::Target::Player(q),
            _ => return Ok(()),
        };
        return crate::human::choices::apply_damage_by(g, p, target, 1, "Orcish Bowmasters", "triggers", by)
            .map(|_| ());
    }
    let ll = crate::engine::life::has_lifelink(g, m);
    let mut dealt = 0;
    match t {
        Tgt::Perm(b) => {
            // one damage: it dies only if that is lethal as the trigger resolves (the target was chosen earlier and
            // may have grown), counting damage already marked on it (CR 120.3, 704.5g)
            dealt = crate::engine::life::aimed_damage(g, p, Some(m), b, 1, None)?;
        }
        Tgt::Player(q) => {
            dealt = crate::impls::noncombat_damage::dealing(g, Some(m), |g| {
                crate::engine::life::lose_life_dealt(g, q, 1, Some(p), "triggers", None)
            })?;
        }
        _ => {}
    }
    crate::engine::life::lifelink(g, m, ll, dealt)
}

/// the tag-driven enters triggers, as they resolve (Python's `etb_once`)
pub fn etb_once(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    // the choice made as the trigger went on the stack is this item's alone: take it now, so nothing the untargeted tags
    // below do can read it (a `target_window` they reach would otherwise take it)
    let mut stored = g.trig_choice.take();
    let cd = g.perm(m).cd.unwrap();
    let d = g.db.get(cd);
    let t = d.tags.clone();
    let (scryfall, is_spell) = (d.source_scryfall(), d.instant || d.sorcery);
    let opps: Vec<PlayerId> = g.opps(p).collect();
    if t.has(Tag::Chromemox) {
        crate::engine::tutors::chrome_imprint(g, p, m)?;
    }
    if t.has(Tag::Endraze) {
        // End-Raze Forerunners: other creatures you control get +2/+2 and gain vigilance and trample until end of turn:
        // the ones there as it resolves (CR 611.2c), not the source and not a later entrant
        let others: Vec<PermId> =
            g.player(p).perms.iter().copied().filter(|&x| x != m && g.is_creature(x) && !g.perm(x).phased).collect();
        for x in others {
            let y = g.perm_mut(x);
            y.eot_pt.0 += 2;
            y.eot_pt.1 += 2;
            crate::impls::partials::eot_kw(g, x, "vigilance");
            crate::impls::partials::eot_kw(g, x, "trample");
        }
    }
    if t.has(Tag::Recruit) {
        crate::engine::tutors::tutor(g, p, "cre2", "Imperial Recruiter")?; // Imperial Recruiter: creature with power 2 or less
    }
    if t.has(Tag::Titan) {
        make_tokens(
            g,
            p,
            Tokens { types: vec!["zombie"], color: Some(Colors::from_letters("B")), ..Tokens::new(2, 2) },
        )?;
    }
    if t.has(Tag::Archon)
        && !opps.is_empty()
        && let Some(ch) = etb_take_choice(g, p, m, EtbTarget::Opponent, stored.take())?
        && let Some(q) = ch.player(0)
    {
        archon_trig(g, p, Some(q))?;
    }
    if t.has(Tag::Gray) {
        let dev: i32 = 2 + g
            .player(p)
            .perms
            .iter()
            .filter(|&&x| x != m)
            .filter_map(|&x| g.perm(x).cd)
            .filter(|&c| g.db.get(c).perm)
            .map(|c| g.db.get(c).devotion_to("B") as i32)
            .ssum();
        let dev = dev.min(10);
        for &q in &opps {
            lose_life(g, q, dev, Some(p), "drain", None)?;
        }
        gain(g, p, dev * opps.len() as i32)?;
    }
    if t.has(Tag::Wurm) {
        // -2/-2 to each at once; the 2 life for each that dies is its own trigger ('wurmdrain', in die_rest)
        let hits: Vec<(PermId, i32)> = opps.iter().flat_map(|&q| g.player(q).perms.clone()).map(|x| (x, 2)).collect();
        crate::engine::life::shrink_creatures(g, &hits, false)?;
    }
    if t.has(Tag::Rsd) {
        crate::engine::tutors::tutor(g, p, "any", "Rune-Scarred Demon")?;
    }
    if (t.has(Tag::Witness) || t.has(Tag::Wall))
        && let Some(ch) = etb_take_choice(g, p, m, EtbTarget::Grave, stored.take())?
        && let Some(c) = ch.card(0)
    {
        ai::regrow_take(g, p, c);
    }
    if t.has(Tag::Atraxa) {
        crate::engine::tutors::atraxa_reveal(g, p)?;
    }
    if let Some(n) = t.int(Tag::Draw)
        && !is_spell
    {
        draw(g, p, n.max(0) as u32, false)?;
    }
    if t.has(Tag::Skate) {
        for x in g.player(p).perms.clone() {
            let y = g.perm_mut(x);
            if y.plus > 0 {
                y.plus = (y.plus * 2).min(200);
            }
        }
    }
    if t.has(Tag::Bowmasters) && !opps.is_empty() {
        // "deals 1 damage to any target": chosen as it went on the stack (`etb_once_choice`), checked again as it resolves
        // (CR 608.2b: with its target gone the damage is not dealt; the amass is not targeted and still happens)
        if let Some(ch) = etb_take_choice(g, p, m, EtbTarget::Bowmasters, stored.take())? {
            bowmasters_apply(g, p, m, &ch)?;
        }
        amass(g, p, 1)?;
    }
    if let Some(r) = t.str(Tag::Rem)
        && t.has(Tag::Etb)
        && !rem_is_static(r)
        && let Some(ch) = etb_take_choice(g, p, m, EtbTarget::Removal, stored.take())?
    {
        match ch.targets.first().map(|x| x.1) {
            // "return target spell": it leaves the stack for its owner's hand (not a counter)
            Some(crate::engine::choice::Tgt::Item(id)) => crate::engine::stack::resolve_counter(g, p, cd, id)?,
            _ => {
                if let Some(x) = ch.perm(0) {
                    crate::engine::removal::etb_removal_apply(g, p, m, x)?;
                }
            }
        }
    }
    if t.has(Tag::Heir) {
        // Sephiroth, Planet's Heir: opponents' creatures get -2/-2
        let hits: Vec<(PermId, i32)> = opps.iter().flat_map(|&q| g.player(q).perms.iter().map(|&x| (x, 2))).collect();
        crate::engine::life::shrink_creatures(g, &hits, false)?;
    }
    if t.has(Tag::Suntitan)
        && let Some(ch) = etb_take_choice(g, p, m, EtbTarget::Grave, stored.take())?
        && let Some(c) = ch.card(0)
    {
        sun_titan_return(g, p, c)?;
    }
    if t.has(Tag::Dualcaster) {
        // copy a spell: approximated as copying your last instant/sorcery (no card carries the tag now: Dualcaster Mage
        // copies through impls/threats.rs and `cast::copy_spell`). The copy is yours, so your magecraft triggers.
        let last = g.player(p).gy.iter().rev().copied().find(|&x| g.db.get(x).instant || g.db.get(x).sorcery);
        if let Some(last) = last {
            crate::engine::cast::magecraft(g, p, Some(last), true)?;
            if let Some(n) = g.db.get(last).tags.int(Tag::Draw) {
                draw(g, p, n.max(0) as u32, false)?;
            }
        }
    }
    if t.has(Tag::Uprising) && g.player(p).perms.iter().any(|&x| g.is_creature(x) && epow(g, x) >= 4) {
        draw(g, p, 1, false)?;
    }
    if let Some(n) = t.int(Tag::Tok) {
        let dt = t.has(Tag::Tokdt);
        make_tokens(
            g,
            p,
            Tokens {
                fly: t.has(Tag::Tokfly),
                lifelink: !dt && !t.has(Tag::Tokp),
                dt,
                types: match &*g.db.get(cd).name {
                    "Hornet Queen" | "Nest of Scarabs" => vec!["insect"],
                    "Legion's Landing // Adanto, the First Fort"
                    | "Charismatic Conqueror"
                    | "Mavren Fein, Dusk Apostle" => vec!["vampire"],
                    "Abdel Adrian, Gorion's Ward" | "Firebender Ascension" => vec!["soldier"],
                    "Jadar, Ghoulcaller of Nephalia" | "Tymaret Calls the Dead" => vec!["zombie"],
                    "Kazuul, Tyrant of the Cliffs" => vec!["ogre"],
                    "Moseo, Vein's New Dean" => vec!["pest"],
                    "Saheeli, Consul of Oversight" => vec!["thopter", "artifact"],
                    "Three Blind Mice" => vec!["mouse"],
                    "Urza's Saga" => vec!["construct", "artifact"],
                    _ => vec![],
                },
                color: maker_colors(&t),
                ..Tokens::new(n.max(0) as u32, t.int(Tag::Tokp).unwrap_or(1))
            },
        )?;
    }
    if scryfall {
        // generic enter effects of auto-tagged cards
        if let Some(k) = t.str(Tag::Tut) {
            let by = g.db.get(cd).name.to_string();
            let k = crate::ai::decks::tut_kind(g, p, k);
            crate::engine::tutors::tutor(g, p, &k, &by)?;
        }
        if let Some(n) = t.int(Tag::Treas) {
            add_treasure(g, p, n)?;
        }
        if let Some(n) = t.int(Tag::Drainetb) {
            for &q in &opps {
                lose_life(g, q, n, Some(p), "drain", None)?;
            }
        }
        if t.has(Tag::Edictetb) {
            for &q in &opps {
                edict(g, q, false)?;
            }
        }
    }
    if t.has(Tag::Tokbig) {
        // Trostani's Summoner: a 2/2 white Knight, a 3/3 green Centaur, a 4/4 green Rhino
        for (sz, col, kind, kw) in
            [(2, "W", "knight", "vigilance"), (3, "G", "centaur", ""), (4, "G", "rhino", "trample")]
        {
            let mut data = PermData::default();
            if !kw.is_empty() {
                data.set(DataKey::Kws, Val::List(vec![Val::Str(kw)]));
            }
            make_tokens(
                g,
                p,
                Tokens { color: Some(Colors::from_letters(col)), types: vec![kind], data, ..Tokens::new(1, sz) },
            )?;
        }
    }
    match t.str(Tag::Fill) {
        Some("stitcher") => mill(g, p, 3)?,
        Some("wayfinder") => {
            let n = g.player(p).library.len().min(4);
            let mut top: Vec<CardId> = (0..n).map(|_| g.player_mut(p).library.pop().unwrap()).collect();
            if !top.is_empty() {
                // "reveal the top four cards of your library": the whole table sees them
                let names: Vec<&str> = top.iter().map(|&c| g.db.get(c).name.as_ref()).collect();
                crate::glog!(
                    g,
                    "    {} reveals the top {} cards of their library: {}",
                    g.player(p).name,
                    top.len(),
                    names.join(", ")
                );
            }
            // the titania deck leaves its fetch lands in the graveyard, where Titania returns them
            let keep_fetch = crate::impls::titania::is_deck(g.player(p).key);
            if crate::human::is_human(g, p) {
                // "you may put a land card from among them into your hand": the person picks one, or none
                let lands: Vec<CardId> = top.iter().copied().filter(|&c| g.db.get(c).land).collect();
                let prompt = "Satyr Wayfinder: put which land card into your hand?";
                if let Some(l) = crate::human::gaps_t2::pick_card(g, p, &lands, prompt, Some("none"))?
                    && let Some(i) = top.iter().position(|&c| c == l)
                {
                    top.remove(i);
                    g.player_mut(p).hand.push(l);
                    g.player_mut(p).seen.insert(l);
                    crate::glog!(g, "    {} puts {} into their hand", g.player(p).name, g.db.get(l).name);
                }
            } else if let Some(i) =
                top.iter().position(|&c| g.db.get(c).land && !(keep_fetch && g.db.get(c).tag(Tag::F)))
            {
                let l = top.remove(i);
                g.player_mut(p).hand.push(l);
                crate::glog!(g, "    {} puts {} into their hand", g.player(p).name, g.db.get(l).name);
            }
            for c in top {
                g.player_mut(p).gy.push(c);
                if is_keyspell(g, c) {
                    g.player_mut(p).stat("key_milled", 1);
                }
            }
        }
        _ => {}
    }
    Ok(())
}

/// Archon of Cruelty: an opponent sacrifices a creature, discards a card and loses 3 life; you gain 3 and draw
pub fn archon_trig(g: &mut Game, p: PlayerId, q: Option<PlayerId>) -> Res {
    let q = if q.is_none() && crate::human::is_human(g, p) {
        // the person picks the opponent
        let Some(q) =
            crate::human::choices::target_opponent(g, p, "Archon of Cruelty", crate::cards::Colors::from_letters("B"))?
        else {
            return Ok(());
        };
        Some(q)
    } else {
        q
    };
    let opps: Vec<PlayerId> = crate::engine::choice::target_opps(g, p);
    let Some(q) = q.or_else(|| max_by(&opps, |o| threat(g, p, o))) else { return Ok(()) };
    edict(g, q, false)?;
    let n = hand_count(g, q) as u64;
    if crate::human::is_human(g, q) {
        crate::engine::cast::discard_worst(g, q, 1)?; // the person chooses the card
    } else if n > 0 {
        let i = g.rng.below(n) as usize;
        discard_index(g, q, i)?;
    }
    lose_life(g, q, 3, Some(p), "drain", None)?;
    gain(g, p, 3)?;
    draw(g, p, 1, false)
}

/// what losing m to a sacrifice costs its controller: its value, or less when Marchesa will return it
pub fn sac_worth(g: &Game, m: PermId) -> f64 {
    let v = pval(g, m);
    let x = g.perm(m);
    if g.player(x.owner).borrowed.contains(&m) {
        return -0.5 * v; // stolen until end of turn: free to lose
    }
    if x.token && crate::impls::marchesa::doomed(g, m) {
        return crate::impls::marchesa::STAIR_DOOMED * v; // a Tombspawn dies at the end step anyway: edicts and outlets take it first
    }
    if g.marchesa_on && g.is_creature(m) && !x.token && x.plus > 0 && !finality(g, m) {
        return cardcode::marchesa_sac_worth(g, m, v); // (a finality counter: it is exiled, Marchesa returns nothing)
    }
    // under its controller's Eldrazi Monument a creature is a permanent indestructible flier: kept unless a death pays
    if g.monument_deck && g.is_creature(m) && crate::impls::marchesa::monument_live(g, x.owner) {
        return v + crate::impls::marchesa::MON_KEEP;
    }
    v
}

/// q sacrifices the creature it values least (least_power: among those with the least power, Witch-king)
pub fn edict(g: &mut Game, q: PlayerId, least_power: bool) -> Res {
    edict_nth(g, q, least_power, 1, 1)
}

/// `edict` for the i-th of n sacrifices (a person's prompt says "(1 of 2)" when n is more than one)
pub fn edict_nth(g: &mut Game, q: PlayerId, least_power: bool, i: usize, n: usize) -> Res {
    let mut cr: Vec<PermId> =
        g.player(q).perms.iter().copied().filter(|&m| g.is_creature(m) && !g.perm(m).phased && !no_sac(g, m)).collect();
    if !cr.is_empty() && least_power {
        let lo = cr.iter().map(|&m| epow(g, m)).min().unwrap();
        cr.retain(|&m| epow(g, m) == lo);
    }
    if crate::human::is_human(g, q) && !cr.is_empty() {
        let why = match n {
            1 => "Sacrifice a creature (edict)".to_string(),
            _ => format!("Sacrifice a creature (edict) ({i} of {n})"),
        };
        return crate::human::choices::sacrifice_creature(g, q, &cr, &why);
    }
    if let Some(m) = crate::ai::values::read_as(g, q, || {
        min_by(&cr, |x| sac_worth(g, x) + crate::ai::table_fixes::steal_cost(g, q, x)) // --- ai-table-fixes: AI_SACSTEAL
    }) {
        let name = g.perm(m).name.to_string();
        die(g, m, "sac")?;
        if !g.perm(m).on_bf {
            crate::glog!(g, "    {} sacrifices {} (edict)", g.player(q).name, name);
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ lands
/// the basic land cards (Wastes is basic: a colourless deck's Wayfarer's Bauble, Solemn Simulacrum and Burnished Hart find it)
pub const BASIC_LANDS: [&str; 6] = ["Forest", "Island", "Plains", "Swamp", "Mountain", "Wastes"];

fn basics_in(g: &Game, p: PlayerId) -> Vec<CardId> {
    searchable(g, p).into_iter().filter(|&c| BASIC_LANDS.contains(&&*g.db.get(c).name)).collect()
}

/// search for n basic lands and put them onto the battlefield (tapped or not)
pub fn land_ramp(g: &mut Game, p: PlayerId, n: u32, tapped: bool) -> Res {
    // nothing the lands set off resolves before the shuffle (CR 701.23, 603.3)
    crate::engine::repl::resolving_with(g, |g| {
        let mut basics = basics_in(g, p);
        if agent_search(g, p, &basics, n as usize, "search for basic land cards", false)? {
            return Ok(()); // Opposition Agent: its controller made the search
        }
        ramp_lands(g, p, n, tapped, &mut basics)?;
        crate::engine::tutors::shuffle_library(g, p); // one search, shuffled once, found or not
        Ok(())
    })
}

/// the land card p's search finds among `cands`: a person picks by name, or finds nothing; the AI takes the one that
/// adds most colours p's lands lack (ties at random)
pub fn pick_land(g: &mut Game, p: PlayerId, cands: Vec<CardId>, prompt: &str) -> Res<Option<CardId>> {
    if cands.is_empty() {
        return Ok(None);
    }
    if crate::human::is_human(g, p) {
        let mut names: Vec<String> = cands.iter().map(|&c| g.db.get(c).name.to_string()).collect();
        names.sort();
        names.dedup();
        let choice = crate::human::choices::choose(g, p, "search", prompt, &names, Some("find nothing"), None)?;
        return Ok(choice.and_then(|j| cands.iter().copied().find(|&c| *g.db.get(c).name == *names[j])));
    }
    let have = g.player(p).lands.iter().fold(Colors::NONE, |a, &l| a.union(crate::engine::chars::land_types(g, l)));
    let mut best: Option<(CardId, f64)> = None;
    for &c in &cands {
        let t = g.db.get(c).land_types;
        let new = "WUBRG".chars().filter(|&ch| t.has(ch) && !have.has(ch)).count() as f64;
        let v = new * 10.0 + g.rng.random();
        if best.is_none_or(|b| v > b.1) {
            best = Some((c, v));
        }
    }
    Ok(best.map(|b| b.0))
}

/// p searches its library for a land card `ok` accepts, puts it onto the battlefield (`tapped` or as the land's own
/// rules say), then shuffles. Every "that player / its controller may search" of a land comes here
pub fn search_land(g: &mut Game, p: PlayerId, ok: &dyn Fn(&Game, CardId) -> bool, tapped: bool) -> Res {
    if crate::human::is_human(g, p) && !crate::human::choices::yes_no(g, p, "Search your library for a land?")? {
        return Ok(());
    }
    search_land_mandatory(g, p, ok, tapped)
}
/// A required land search; finding nothing is legal because the search names a quality.
pub fn search_land_mandatory(g: &mut Game, p: PlayerId, ok: &dyn Fn(&Game, CardId) -> bool, tapped: bool) -> Res {
    crate::engine::repl::resolving_with(g, |g| {
        let cands: Vec<CardId> = searchable(g, p).into_iter().filter(|&c| g.db.get(c).land && ok(g, c)).collect();
        let prompt = format!("Search for a land to put onto the battlefield{}", if tapped { " tapped" } else { "" });
        if agent_search(g, p, &cands, 1, "search for a land card", false)? {
            return Ok(()); // Opposition Agent
        }
        if let Some(c) = pick_land(g, p, cands, &prompt)?
            && take_found(g, p, c)
        {
            crate::glog!(g, "    {} searches for {}", g.player(p).name, g.db.get(c).name);
            let how = crate::engine::turn::PutIn { tapped, ..Default::default() };
            crate::engine::turn::land_put_in(g, p, c, how)?;
        }
        crate::engine::tutors::shuffle_library(g, p);
        Ok(())
    })
}

/// A removal rider says its controller may search, separately from failure to find during a search.
pub fn optional_land_ramp(g: &mut Game, p: PlayerId, n: u32, tapped: bool) -> Res {
    if crate::human::is_human(g, p) && !crate::human::choices::yes_no(g, p, "Search your library for a basic land?")? {
        return Ok(());
    }
    land_ramp(g, p, n, tapped)
}

/// the basic lands of one search put onto the battlefield, from `basics` (what the search saw as it began)
fn ramp_lands(g: &mut Game, p: PlayerId, n: u32, tapped: bool, basics: &mut Vec<CardId>) -> Res {
    let human = crate::human::is_human(g, p);
    for _ in 0..n {
        let c = if human {
            let prompt =
                format!("Search for a basic land to put onto the battlefield{}", if tapped { " tapped" } else { "" });
            let Some(c) = crate::human::choices::pick_basic(g, p, &prompt, basics)? else { return Ok(()) };
            c
        } else {
            let Some(&c) = g.rng.choice(basics) else { return Ok(()) };
            basics.remove(basics.iter().position(|&x| x == c).unwrap());
            c
        };
        if take_found(g, p, c) {
            let how = crate::engine::turn::PutIn { tapped, ..Default::default() };
            crate::engine::turn::land_put_in(g, p, c, how)?;
        }
    }
    Ok(())
}

/// the lands that just entered under p's control: the land-enters event for card code (`Event::LandEnters`), and their
/// compiled enter triggers (a Temple's scry, a gain land's life, a surveil land's surveil), which go on the stack
/// through the ability language (Phase 3: one path; the engine's own `land_etb_fx` is gone). Returns the lands it just
/// swept: the ones that entered.
pub fn lands_entered(g: &mut Game, p: PlayerId) -> Res<Vec<PermId>> {
    let mut entered = vec![];
    for l in g.player(p).lands.clone() {
        if g.perm(l).data.truthy(DataKey::In) {
            continue;
        }
        g.perm_mut(l).data.set(DataKey::In, Val::Bool(true));
        entered.push(l);
        // the land-enters event (Yoshimaru): once per land, whatever put it onto the battlefield; before the Blood
        // Moon check, which takes the land's own abilities but not what other permanents see
        if !g.hooks.is_empty() && !g.over {
            fire_trigger(g, Event::LandEnters, Call::Etb { p, m: l })?;
        }
        // Blood Moon: a plain Mountain has no enters trigger; nor has a card played as its land face (the compiled
        // trigger is the front face's: Witch Enchanter's destroy)
        if crate::engine::mana::moon_land(g, l) || g.perm(l).data.truthy(DataKey::LandFace) {
            continue;
        }
        let etb =
            g.db.get(g.perm(l).card())
                .abilities
                .iter()
                .any(|a| matches!(a, crate::dsl::model::Ability::Triggered { event, .. } if event == "etb"));
        if etb && !g.over {
            crate::dsl::fire(g, "etb", crate::dsl::Fired { perm: Some(l), owner: Some(p), ..Default::default() })?;
        }
    }
    Ok(entered)
}

/// A land entered under p's control: landfall. The land the sweep found is the cause of the event for the doublers that
/// care what entered (Gandalf the White: a legendary or artifact land; Panharmonicon: a creature or artifact land). One
/// call is one land; if the sweep found none (a state check swept it first), no doubler adds anything.
pub fn landfall(g: &mut Game, p: PlayerId) -> Res {
    let land = lands_entered(g, p)?.first().copied();
    // no landfall for a land that was exiled instead of entering
    if land.is_none() {
        if let Some(i) = g.lands_kept_out.iter().position(|&q| q == p) {
            g.lands_kept_out.remove(i);
            return Ok(());
        }
    }
    landfall_of(g, p, land)
}

/// the landfall event of one land of p's, already swept by `lands_entered`; `land` is its cause
pub(crate) fn landfall_of(g: &mut Game, p: PlayerId, land: Option<PermId>) -> Res {
    let inline = (has(g, p, Tag::Landfall2)
        || crate::impls::lands::controlled(g, p).any(|l| card_tag(g, l, Tag::Fotd)))
    .then_some(p);
    let copies = hooks::listener_copies_for(g, Event::Landfall, "landfall", land, inline);
    let passes = 1 + copies.iter().copied().max().unwrap_or(0);
    // one landfall event: no queued trigger of it resolves before every pass has triggered (CR 603.3), so what an
    // earlier pass makes (a Scute Swarm's copy) is not a listener of a later one. Held only when there is a later pass.
    let hold = passes > 1;
    if hold {
        g.resolving += 1;
    }
    let mut r = Ok(());
    for k in 0..passes {
        r = landfall_once(g, p, k, &copies, land); // each pass after the first is a repeat of the landfall triggers
        if r.is_err() || g.over {
            break;
        }
    }
    if hold {
        g.resolving -= 1;
    }
    r?;
    if hold && g.resolving == 0 && !g.trig_queue.is_empty() && !g.over {
        crate::engine::stack::flush_triggers(g)?;
    }
    Ok(())
}

fn landfall_once(g: &mut Game, p: PlayerId, pass: i32, copies: &[i32], land: Option<PermId>) -> Res {
    let repeat = pass > 0;
    let own_pass = copies[p.0 as usize] >= pass;
    // an opponent's Elesh Norn, Mother of Machines: the permanents' landfall effects below don't trigger (the
    // compiled and card-code ones are blanked where they fire, a graveyard card's not at all)
    let blanked = hooks::enter_silenced(g, p, land);
    let felidars = if blanked || !own_pass { vec![] } else { find(g, p, Tag::Landfall2) };
    for r in felidars {
        if crate::human::is_human(g, p) {
            // "choose one": a 2/2 Cat Beast, or a +1/+1 counter on each creature you control and vigilance until end of turn
            if !trigger_window(g, p, Some(r), "choose one: a 2/2 Cat, or +1/+1 counters and vigilance", None)? {
                continue;
            }
            let labels = vec![
                "Create a 2/2 white Cat Beast creature token".to_string(),
                "Put a +1/+1 counter on each creature you control; they gain vigilance until end of turn".to_string(),
            ];
            let k = crate::human::choices::choose_one(g, p, "choose", "Felidar Retreat: choose a mode", &labels)?;
            if k == 0 {
                crate::impls::trostani_misc::retreat_cat(g, p)?;
            } else {
                crate::impls::trostani_misc::retreat_counter_mode(g, p)?;
            }
            continue;
        }
        crate::impls::trostani_misc::retreat_ai(g, p)?; // Felidar Retreat: the AI chooses a mode (Cat, or counters)
    }
    let lands: Vec<PermId> = crate::impls::lands::controlled(g, p).collect();
    let fields = lands.iter().filter(|&&l| g.db.get(g.perm(l).card()).tag(Tag::Fotd)).count();
    let mut names: Vec<CardId> = lands.iter().map(|&l| g.perm(l).card()).collect();
    names.sort();
    names.dedup();
    if own_pass && !blanked && fields > 0 && names.len() >= 7 {
        // Field of the Dead: 7+ lands with different names
        for _ in 0..fields {
            make_tokens(
                g,
                p,
                Tokens { types: vec!["zombie"], color: Some(Colors::from_letters("B")), ..Tokens::new(1, 2) },
            )?;
        }
    }
    if g.dsl_on {
        crate::dsl::fire_where(
            g,
            "landfall",
            crate::dsl::Fired { player: Some(p), perm: land, repeat, ..Default::default() },
            &|_, q| copies[q.0 as usize] >= pass,
        )?;
    }
    if !g.hooks.is_empty() {
        hooks::fire_trigger_entering(
            g,
            Event::Landfall,
            Call::Player { p },
            &|g, s| copies[g.perm(s).owner.0 as usize] >= pass,
            repeat,
            land,
        )?;
    }
    // a graveyard card's ability is no permanent's: once; Hushbringer stops abilities in every zone
    let hushed_land = land.is_some_and(|l| g.is_creature(l)) && repl::hushed(g);
    if repeat || hushed_land { Ok(()) } else { cardcode::gy_landfall(g, p) }
}

/// search for a basic land and put it into your hand (landcycling, Land Tax)
pub fn land_to_hand(g: &mut Game, p: PlayerId) -> Res {
    lands_to_hand(g, p, 1)
}

/// one search for up to n basic lands, then one shuffle
pub fn lands_to_hand(g: &mut Game, p: PlayerId, n: u32) -> Res {
    let mut basics = basics_in(g, p);
    if agent_search(g, p, &basics, n as usize, "search for basic land cards", false)? {
        return Ok(());
    }
    hand_lands(g, p, n, &mut basics)?;
    crate::engine::tutors::shuffle_library(g, p);
    Ok(())
}

/// one search for basic lands, some put onto the battlefield and some into the hand (Cultivate), then one shuffle
pub fn land_ramp_and_hand(g: &mut Game, p: PlayerId, n: u32, tapped: bool, to_hand: u32) -> Res {
    crate::engine::repl::resolving_with(g, |g| {
        let mut basics = basics_in(g, p);
        if agent_search(g, p, &basics, (n + to_hand) as usize, "search for basic land cards", false)? {
            return Ok(());
        }
        ramp_lands(g, p, n, tapped, &mut basics)?;
        hand_lands(g, p, to_hand, &mut basics)?;
        crate::engine::tutors::shuffle_library(g, p);
        Ok(())
    })
}

fn hand_lands(g: &mut Game, p: PlayerId, n: u32, basics: &mut Vec<CardId>) -> Res {
    for _ in 0..n {
        let c = if crate::human::is_human(g, p) {
            let prompt = "Search for a basic land to put into your hand";
            let Some(c) = crate::human::choices::pick_basic(g, p, prompt, basics)? else { break };
            c
        } else {
            let Some(&c) = g.rng.choice(basics) else { break };
            basics.remove(basics.iter().position(|&x| x == c).unwrap());
            c
        };
        if take_found(g, p, c) {
            g.player_mut(p).hand.push(c);
            crate::glog!(g, "    {} reveals {} and puts it into their hand", g.player(p).name, g.db.get(c).name);
        }
    }
    Ok(())
}

/// the cards p can find when searching its library (Aven Mindcensor: only the top four)
pub fn searchable(g: &Game, p: PlayerId) -> Vec<CardId> {
    searchable_in(g, p, p)
}

/// the cards p can find when searching `of`'s library: an opposing Aven Mindcensor limits p, whoever's library it is
pub fn searchable_in(g: &Game, p: PlayerId, of: PlayerId) -> Vec<CardId> {
    let lib = &g.player(of).library;
    lib[search_from(g, p, lib.len())..].to_vec()
}

/// where the part of a `len`-card library that p may search begins (its end is the top)
fn search_from(g: &Game, p: PlayerId, len: usize) -> usize {
    hooks::min_search_limit(g, p).map_or(0, |n| len.saturating_sub(n as usize))
}

/// p found card c searching its own library, and it leaves the library. **Every card a search of one's own library
/// finds comes here**, a person's and the AI's: what changes a search (with `searchable`, Aven Mindcensor) is asked in
/// these two places and nowhere else. False: c goes nowhere else — it is not among the cards p may search, or p exiles
/// it instead under an opponent's Opposition Agent.
pub fn take_found(g: &mut Game, p: PlayerId, c: CardId) -> bool {
    let from = search_from(g, p, g.player(p).library.len());
    let Some(i) = g.player(p).library[from..].iter().position(|&x| x == c) else { return false };
    g.player_mut(p).library.remove(from + i);
    match agent_for(g, p) {
        Some(a) => {
            agent_take(g, a, p, c);
            false
        }
        None => true,
    }
}

/// The end of p's search, for the cards it found (already out of the library): an opponent's Opposition Agent takes
/// them, then the library is shuffled (`tutors::shuffle_library`: what hears a search hears it once, also when nothing
/// was found). Returns the cards p has to put somewhere.
pub fn searched(g: &mut Game, p: PlayerId, mut found: Vec<CardId>) -> Vec<CardId> {
    if let Some(a) = agent_for(g, p) {
        for c in found.drain(..) {
            agent_take(g, a, p, c); // Opposition Agent
        }
    }
    crate::engine::tutors::shuffle_library(g, p);
    found
}

/// Opposition Agent: "You control your opponents while they're searching their libraries." Its controller makes every
/// decision of p's search: which of the cards `legal` (what the searching effect lets p find among what p can search)
/// are found, at most k. `must`: the effect asks for a card of no named quality, so one is found (CR 701.19b). The cards
/// found are exiled for that player (`searched`), and the library is shuffled. False when nobody controls p's search:
/// then nothing happens here and p's own code searches.
pub fn agent_search(g: &mut Game, p: PlayerId, legal: &[CardId], k: usize, what: &str, must: bool) -> Res<bool> {
    let Some(a) = agent_for(g, p) else { return Ok(false) };
    let found = agent_picks(g, a, p, legal, k, what, must)?;
    searched(g, p, found);
    Ok(true)
}

/// `agent_search`'s choice alone: what a (the Agent's controller) finds for p, taken out of the zone it was in. The
/// caller ends the search (`searched`)
pub fn agent_picks(
    g: &mut Game,
    a: PlayerId,
    p: PlayerId,
    legal: &[CardId],
    k: usize,
    what: &str,
    must: bool,
) -> Res<Vec<CardId>> {
    let mut left = legal.to_vec();
    let mut found = vec![];
    while found.len() < k && !left.is_empty() {
        let pick = if crate::human::is_human(g, a) {
            let mut pool: Vec<CardId> = vec![];
            for &c in &left {
                if !pool.iter().any(|&x| g.db.get(x).name == g.db.get(c).name) {
                    pool.push(c);
                }
            }
            pool.sort_by(|&x, &y| g.db.get(x).name.cmp(&g.db.get(y).name));
            let labels: Vec<String> = pool.iter().map(|&c| crate::human::choices::card_label(g, c)).collect();
            let prompt = format!("Opposition Agent: you search {}'s library ({what})", g.player(p).name);
            let way_out = (!must).then_some("find nothing");
            crate::human::choices::choose(g, a, "search", &prompt, &labels, way_out, None)?.map(|i| pool[i])
        } else {
            max_by(&left, |c| crate::engine::tutors::card_worth(g, p, c, false) * 100.0 + g.db.get(c).cmc as f64)
        };
        let Some(c) = pick else { break };
        if let Some(i) = left.iter().position(|&x| x == c) {
            left.remove(i);
        }
        let pl = g.player_mut(p);
        if let Some(i) = pl.library.iter().position(|&x| x == c) {
            pl.library.remove(i);
            found.push(c);
        } else if let Some(i) = pl.gy.iter().position(|&x| x == c) {
            pl.gy.remove(i); // a search of library and graveyard (Doomsday)
            found.push(c);
        }
    }
    Ok(found)
}

/// p searches its library for up to k cards matching `pred`, for a person and the AI alike: a person picks them
/// (`choices::search`, and may fail to find), the AI takes what `ai` picks of the matching cards it can find. Returns
/// the cards p has to put somewhere, taken out of the library, which is shuffled (`searched`).
pub fn search_cards(
    g: &mut Game,
    p: PlayerId,
    k: usize,
    prompt: &str,
    pred: &dyn Fn(&Game, CardId) -> bool,
    ai: &mut dyn FnMut(&mut Game, &[CardId]) -> Vec<CardId>,
) -> Res<Vec<CardId>> {
    if crate::human::is_human(g, p) {
        return crate::human::choices::search(g, p, pred, k, prompt, true);
    }
    let cands: Vec<CardId> = searchable(g, p).into_iter().filter(|&c| pred(g, c)).collect();
    if agent_search(g, p, &cands, k, prompt, false)? {
        return Ok(vec![]);
    }
    let mut found = vec![];
    for c in ai(g, &cands).into_iter().take(k) {
        let lib = &mut g.player_mut(p).library;
        if let Some(i) = lib.iter().position(|&x| x == c) {
            lib.remove(i);
            found.push(c);
        }
    }
    Ok(searched(g, p, found))
}

/// p creates n Treasure tokens (through the token machinery, so Academy Manufactor, Xorn, Chatterfang and token
/// doublers apply)
pub fn add_treasure(g: &mut Game, p: PlayerId, n: i32) -> Res {
    if n <= 0 {
        return Ok(());
    }
    make_artifact_tokens(g, p, "Treasure", n)
}

/// create n Treasure / Food / Clue tokens, applying Academy Manufactor and token doubling (common.make_artifact_tokens)
pub fn make_artifact_tokens(g: &mut Game, p: PlayerId, kind: Sym, n: i32) -> Res {
    make_artifact_tokens_tapped(g, p, kind, n, false)
}

/// the same, and `tapped`: the Treasures come in tapped (Tataru Taru) -- they also do under an "artifacts enter tapped"
/// replacement. A tapped Treasure can't make mana (its ability needs {T}) until its owner's untap step.
pub fn make_artifact_tokens_tapped(g: &mut Game, p: PlayerId, kind: Sym, n: i32, tapped: bool) -> Res {
    if n <= 0 {
        return Ok(());
    }
    if crate::impls::draconic_visitor::active(g, p) {
        return crate::impls::draconic_visitor::replace(g, p, n as u32).map(|_| ());
    }
    // u32 then i32 a third of its range: Manufactor's three kinds still sum inside it (the doublers are capped)
    let n = (n as u32).saturating_mul(repl::token_mult(g, p)).min(i32::MAX as u32 / 3) as i32;
    let manufactor = repl::manufactor(g, p);
    let kinds: Vec<Sym> = if manufactor { vec!["Treasure", "Food", "Clue"] } else { vec![kind] };
    let tap_all = repl::enters_tapped(g, p, None);
    for &k in &kinds {
        let pl = g.player_mut(p);
        match k {
            "Treasure" => {
                pl.treasures = pl.treasures.saturating_add(n as u32);
                pl.tapped_treasures = pl.tapped_treasures.saturating_add((tapped || tap_all) as u32 * n as u32);
            }
            "Food" => pl.foods = pl.foods.saturating_add(n as u32),
            _ => pl.clues = pl.clues.saturating_add(n as u32),
        }
    }
    note_tokens(g, p, (n * kinds.len() as i32) as u32);
    if !g.hooks.is_empty() {
        let total = n * kinds.len() as i32;
        fire_trigger(g, Event::TokenCreated, Call::ArtifactTokens { p, kinds, n: total })?;
    }
    Ok(())
}

/// Sun Titan's target as it attacks: the person's permanent card with mana value 3 or less, or none; the AI's best
fn sun_titan_target(g: &mut Game, p: PlayerId, t: &crate::cards::Tags) -> Res<Option<CardId>> {
    let cs: Vec<CardId> = g.player(p).gy.iter().copied().filter(|&c| grave_card_fits(g, t, c)).collect();
    if !crate::human::is_human(g, p) || cs.is_empty() {
        return Ok(grave_pick(g, p, t));
    }
    let labels: Vec<String> = cs.iter().map(|&c| crate::human::choices::card_label(g, c)).collect();
    let prompt =
        "Sun Titan: return which permanent card with mana value 3 or less from your graveyard to the battlefield?";
    Ok(crate::human::choices::choose(g, p, "target", prompt, &labels, Some("none"), None)?.map(|k| cs[k]))
}

/// return the best permanent card with mana value 3 or less from graveyard to the battlefield (a person picks one, or
/// none: "you may return target permanent card")
pub fn sun_titan_return(g: &mut Game, p: PlayerId, x: CardId) -> Res {
    if !g.player(p).gy.contains(&x) {
        return Ok(()); // its target left the graveyard
    }
    let gy = &mut g.player_mut(p).gy;
    let i = gy.iter().position(|&c| c == x).unwrap();
    gy.remove(i);
    if g.db.get(x).land {
        crate::engine::turn::land_put_in(g, p, x, Default::default())?;
    } else {
        enter(g, p, x, Enter::default())?;
    }
    Ok(())
}

// ------------------------------------------------------------------ discards, Tergrid, Opposition Agent
/// q discards these cards from hand: ONE discard event (CR 603.2: "one or more cards" triggers once for the whole
/// instruction). The trigger queue is held while the cards move; then each card fires `Event::Discard`, the cards that
/// reached the graveyard fire `Event::CardsToGy`, the batch fires `Event::DiscardBatch` once, Tergrid takes what is in
/// a graveyard, and the queue is flushed. Only cards really in the hand (`values::hand_proper`) are discarded: a card
/// exiled with "you may play it" is held in `hand` here but is in exile. A commander goes to the command zone (still
/// discarded). Necropotence is a late `Event::Discard` hook, not code here. A card with madness (`madness::MADNESS`) is
/// exiled instead of going to a graveyard (it fires `Event::Discard` but not `Event::CardsToGy`, and no `discard_pending`
/// entry: Tergrid and Necropotence never see it); its madness trigger is queued after the cards' own Discard triggers.
pub fn discard_cards(g: &mut Game, q: PlayerId, cards: &[CardId]) -> Res {
    if cards.is_empty() {
        return Ok(());
    }
    crate::engine::repl::resolving_with(g, |g| discard_held(g, q, cards))
}

/// Channel (and every "discard this card" cost): p discards card c from the hand as a cost, one discard event, so
/// Necropotence, Tergrid, madness and the discard payoffs see it. False, nothing done, when c is not really in the hand
/// (an exiled card held there with permission to play it cannot be channelled). The caller pays the mana first.
pub fn channel_discard(g: &mut Game, p: PlayerId, c: CardId) -> Res<bool> {
    if !crate::engine::values::hand_proper(g, p).contains(&c) {
        return Ok(false);
    }
    discard_cards(g, p, &[c])?;
    Ok(true)
}

/// q has a `discard_pending` entry for card c from discard event `ev` (`Game::discard_ev` inside a Discard trigger)
pub fn has_discard_pending(g: &Game, q: PlayerId, c: CardId, ev: u32) -> bool {
    g.player(q).discard_pending.contains(&(c, ev))
}

/// use up the `discard_pending` entry of card c from discard event `ev` of q's (a card that discard put in q's graveyard,
/// not yet taken out by one of the triggers that act on "that card"): false when there is none, so the trigger finds
/// nothing to act on. An entry of another event is never used.
pub fn take_discard_pending(g: &mut Game, q: PlayerId, c: CardId, ev: u32) -> bool {
    let pl = g.player_mut(q);
    match pl.discard_pending.iter().position(|&x| x == (c, ev)) {
        Some(i) => {
            pl.discard_pending.remove(i);
            true
        }
        None => false,
    }
}

/// the body of `discard_cards`, run with the trigger queue held
fn discard_held(g: &mut Game, q: PlayerId, cards: &[CardId]) -> Res {
    g.discard_events += 1;
    let ev = g.discard_events; // this call is one discard event: its entries and its triggers carry this number
    let mut proper = crate::engine::values::hand_proper(g, q);
    let mut done = vec![];
    let mut to_gy = vec![];
    let mut madness = vec![];
    for &c in cards {
        // each real copy is used up as it is discarded: a list that names a card twice cannot take the exiled copy
        let Some(k) = proper.iter().position(|&x| x == c) else {
            continue; // not in the hand (exiled and playable)
        };
        proper.remove(k);
        let pl = g.player_mut(q);
        let Some(i) = pl.hand.iter().position(|&x| x == c) else { continue }; // paid away meanwhile
        pl.hand.remove(i);
        done.push(c);
        if pl.is_commander(c) {
            // a commander in hand (Command Beacon): put into the graveyard (its "put into a graveyard" trigger, Ulamog's,
            // happens), then to the command zone
            gy_arrival(g, q, c, false);
            g.player_mut(q).set_cmd_zone(c, true);
            continue;
        }
        if crate::impls::madness::madness_cost(g, c).is_some() {
            crate::impls::madness::exile_discarded(g, q, c); // madness: exiled instead; its trigger is queued below
            madness.push(c);
            continue;
        }
        let back = crate::impls::karn_cards::shuffles_back(g, c); // Blightsteel Colossus: not put in a graveyard
        put_in_gy(g, q, c);
        if !back {
            crate::impls::t12_brago_meren::note_gy(g, c); // --- Tiers 1/2 (brago-meren)
            to_gy.push(c);
            if g.player(q).gy.contains(&c) {
                g.player_mut(q).discard_pending.push((c, ev)); // the card the "that card" triggers look for
            }
        }
    }
    if done.is_empty() {
        return Ok(());
    }
    crate::engine::gycast::order_batch(g, q, &to_gy)?; // --- gycast: a discard's cards arrived together
    for &c in &done {
        if !g.hooks.is_empty() {
            fire_trigger(g, Event::Discard, Call::Discard { p: q, c, ev })?;
        }
        // (set in every game: the state of a table with no hooked card must not differ from one with, only by this)
        g.player_mut(q).discarded_turn = Some(g.turn_stamp());
    }
    if !g.hooks.is_empty() && !to_gy.is_empty() {
        fire_trigger(g, Event::CardsToGy, Call::Cards { p: q, cards: to_gy })?;
    }
    crate::impls::kefka::discarded(g, q, &done)?; // mayhem
    crate::impls::madness::queue(g, q, &madness)?; // after the cards' own Discard triggers (one late trigger per card)
    if !g.hooks.is_empty() {
        fire_trigger(g, Event::DiscardBatch, Call::Cards { p: q, cards: done.clone() })?;
    }
    for c in done {
        // Tergrid takes the card an entry stands for, and uses it up: the triggers of the discard then find nothing
        if has_discard_pending(g, q, c, ev) {
            let here = |g: &Game| g.player(q).gy.iter().filter(|&&x| x == c).count();
            let before = here(g);
            tergrid_steal(g, q, c, q)?;
            if here(g) < before {
                take_discard_pending(g, q, c, ev);
            }
        }
    }
    Ok(())
}

/// the marks that let p play card id c from the hand as an exiled card: `impulse` ("this turn") and `impulse_long` ("until
/// the end of a turn"). Plot and foretell marks (`u32::MAX - 1 - turn`) are not among them: their own options use them up.
fn play_marks(g: &Game, p: PlayerId, c: CardId) -> usize {
    let pl = g.player(p);
    pl.impulse.iter().filter(|&&x| x == c).count()
        + pl.impulse_long.iter().filter(|x| x.0 == c && x.1 < u32::MAX / 2).count()
}

/// remove one play mark of c: the first `impulse` entry, else the `impulse_long` entry that runs out soonest. By
/// position, one entry per exiled object (never `retain`). True if one was removed.
fn take_play_mark(g: &mut Game, p: PlayerId, c: CardId) -> bool {
    let pl = g.player_mut(p);
    if let Some(i) = pl.impulse.iter().position(|&x| x == c) {
        pl.impulse.remove(i);
        return true;
    }
    let soonest =
        pl.impulse_long.iter().enumerate().filter(|(_, x)| x.0 == c && x.1 < u32::MAX / 2).min_by_key(|(_, x)| x.1);
    if let Some((i, _)) = soonest {
        pl.impulse_long.remove(i);
        if !pl.impulse_long.iter().any(|x| x.0 == c) {
            pl.any_type_ids.retain(|&x| x != c);
        }
        return true;
    }
    false
}

/// is the c p casts from the hand an exiled card held there with a permission (`played_from_hand` says which copy)
pub(crate) fn held_from_exile(g: &Game, p: PlayerId, c: CardId) -> bool {
    let pl = g.player(p);
    pl.adv_done.contains(&c)
        || pl.impulse.contains(&c)
        || pl.impulse_long.iter().any(|x| x.0 == c && x.1 < u32::MAX / 2)
}

/// card c leaves p's hand to be cast or played: when it is held there as an exiled card with a permission to play it
/// (`impulse`, `impulse_long`), that is the copy played. The mark is used up (it would otherwise hide the next real copy
/// of the card drawn, and the end step would exile that copy) and the card counts as cast from exile this turn
/// (`t45_prosper::cast_from_exile`). A card taken from another player (`stolen`, `agent_ids`) is left to the cast code,
/// which has its own rule for it. A card on an adventure (`adv_done`) is one too. True if a mark was used up.
pub fn played_from_hand(g: &mut Game, p: PlayerId, c: CardId) -> bool {
    // a card on an adventure is cast from exile, and is on it no longer
    if let Some(i) = g.player(p).adv_done.iter().position(|&x| x == c) {
        g.player_mut(p).adv_done.remove(i);
        crate::impls::t45_prosper::mark_exile_cast(g, p, c);
        return true;
    }
    let pl = g.player(p);
    if pl.stolen.contains_key(&c) || pl.agent_ids.contains(&c) || !take_play_mark(g, p, c) {
        return false;
    }
    crate::impls::t45_prosper::mark_exile_cast(g, p, c);
    true
}

/// a backstop for card code that plays a land from the hand on its own: marks of c that no copy of c in the hand can
/// carry any more are stale, and are removed
pub fn trim_play_marks(g: &mut Game, p: PlayerId, c: CardId) {
    let pl = g.player(p);
    if pl.stolen.contains_key(&c) || pl.agent_ids.contains(&c) {
        return;
    }
    let held = pl.hand.iter().filter(|&&x| x == c).count();
    let mut any = false;
    while play_marks(g, p, c) > held && take_play_mark(g, p, c) {
        any = true;
    }
    if any {
        crate::impls::t45_prosper::mark_exile_cast(g, p, c);
    }
}

/// q discards the card at position i of `values::hand_proper` (the cards really in the hand)
pub fn discard_index(g: &mut Game, q: PlayerId, i: usize) -> Res {
    let c = crate::engine::values::hand_proper(g, q)[i];
    discard_cards(g, q, &[c])
}

/// q discards n cards at random from the cards really in the hand, as one discard event. Each pick is `below(len)` on
/// what is left (the old one-card-at-a-time loop's RNG calls), so a seed reproduces while no card is exiled-and-playable.
pub fn discard_random(g: &mut Game, q: PlayerId, n: usize) -> Res {
    let mut hand = crate::engine::values::hand_proper(g, q);
    let mut picks = vec![];
    for _ in 0..n {
        if hand.is_empty() {
            break;
        }
        let i = g.rng.below(hand.len() as u64) as usize;
        picks.push(hand.remove(i));
    }
    discard_cards(g, q, &picks)
}

/// Choose n cards of p's hand to discard, one after another with the chooser `pick` (given the cards really in the hand
/// as they would be after the earlier picks), without discarding yet: the caller makes one `discard_cards` call. While
/// the chooser runs the earlier picks are out of the hand, so a chooser that reads the hand (card worth, lands held) sees
/// what a one-card-at-a-time discard showed it; the hand is restored before this returns.
pub fn choose_discards(
    g: &mut Game,
    p: PlayerId,
    n: usize,
    mut pick: impl FnMut(&Game, &[CardId]) -> Option<CardId>,
) -> Vec<CardId> {
    let saved = g.player(p).hand.clone();
    let mut picks = vec![];
    for _ in 0..n {
        let hand = crate::engine::values::hand_proper(g, p);
        if hand.is_empty() {
            break;
        }
        let Some(x) = pick(g, &hand) else { break };
        let h = &mut g.player_mut(p).hand;
        if let Some(i) = h.iter().position(|&y| y == x) {
            h.remove(i);
        }
        picks.push(x);
    }
    g.player_mut(p).hand = saved;
    picks
}

/// Tergrid, God of Fright: whenever an opponent sacrifices a nontoken permanent or discards a permanent card, you may
/// put that card from a graveyard onto the battlefield under your control
pub fn tergrid_steal(g: &mut Game, loser: PlayerId, c: CardId, gy_owner: PlayerId) -> Res {
    let d = g.db.get(c);
    if !(d.perm || d.land) || !g.player(gy_owner).gy.contains(&c) {
        return Ok(());
    }
    for i in 0..g.players.len() {
        let t = PlayerId(i as u8);
        if !g.player(t).alive || t == loser || !has(g, t, Tag::Tergrid) {
            continue;
        }
        // "you may": a person is asked (the AI always takes it)
        if crate::human::is_human(g, t) && !crate::human::gix::tergrid_takes(g, t, c, loser)? {
            continue;
        }
        let gy = &mut g.player_mut(gy_owner).gy;
        let k = gy.iter().position(|&x| x == c).unwrap();
        gy.remove(k);
        if g.db.get(c).land {
            let how = crate::engine::turn::PutIn { owner: Some(gy_owner), ..Default::default() };
            crate::engine::turn::land_put_in(g, t, c, how)?;
        } else {
            enter(g, t, c, Enter { orig: Some(gy_owner), ..Enter::default() })?;
        }
        g.player_mut(t).stat("tergrid_steals", 1);
        crate::glog!(
            g,
            "    Tergrid puts {} onto the battlefield under {}'s control",
            g.db.get(c).name,
            g.player(t).name
        );
        return Ok(());
    }
    Ok(())
}

/// the opponent controlling Opposition Agent while p searches, if any
pub fn agent_for(g: &Game, p: PlayerId) -> Option<PlayerId> {
    let works = |m: PermId| card_tag(g, m, Tag::Agent) && !g.perm(m).phased && !g.perm(m).neutered;
    g.opps(p).find(|&q| g.player(q).perms.iter().any(|&m| works(m)))
}

/// Opposition Agent: the searching player exiles the card; a may play it (held in a's hand here)
pub fn agent_take(g: &mut Game, a: PlayerId, p: PlayerId, c: CardId) {
    let pl = g.player_mut(a);
    pl.hand.push(c);
    pl.agent_ids.push(c);
    pl.stat("agent_takes", 1);
    crate::glog!(
        g,
        "    Opposition Agent: {} takes {} from {}'s search",
        g.player(a).name,
        g.db.get(c).name,
        g.player(p).name
    );
}

/// Event::TokenCreated listeners that hear every token created, a permanent token included (Mirkwood Bats). The event's
/// other listeners mean "an artifact token (Treasure, Food, Clue, Blood counter) entered" and must not hear a creature token.
pub const EVERY_TOKEN: &[&str] = &["Mirkwood Bats"];

fn hears_every_token(g: &Game, src: PermId) -> bool {
    g.perm(src).cd.is_some_and(|c| EVERY_TOKEN.contains(&&*g.db.get(c).name))
}

/// p created k permanent tokens (not the Treasure/Food/Clue/Blood counters, whose makers fire Event::TokenCreated for
/// every listener): the listeners that hear every token are told (`Call::ArtifactTokens` with no kinds)
pub fn permanent_tokens_created(g: &mut Game, p: PlayerId, k: u32) -> Res {
    if k == 0 || !g.hooks.iter().any(|&m| hears_every_token(g, m)) {
        return Ok(()); // cheap gate: fire_trigger_where also takes g.leaving
    }
    hooks::fire_trigger_where(
        g,
        Event::TokenCreated,
        Call::ArtifactTokens { p, kinds: vec![], n: k.min(i32::MAX as u32) as i32 },
        &|g, m| hears_every_token(g, m),
        false,
    )
}

/// p created k tokens: counted for "the number of tokens you created this turn" (Thalisse, Reverent Medium)
pub fn note_tokens(g: &mut Game, p: PlayerId, k: u32) {
    let st = g.turn_stamp();
    let pl = g.player_mut(p);
    // saturating: a safety net only (the doublers are capped, `repl::MULT_CAP`)
    pl.tok_made = if pl.tok_made.0 == Some(st) { (Some(st), pl.tok_made.1.saturating_add(k)) } else { (Some(st), k) };
}
