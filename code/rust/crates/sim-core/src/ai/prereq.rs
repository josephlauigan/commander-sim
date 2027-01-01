//! What must be true, from public information, for a win to happen: asked by the counter importance of a spell
//! (`pool::win_danger`, `combos::combo_imp_seen`). A spell that fails one keeps its ordinary value. The questions the
//! combo lines ask too (who can lose, enters triggers, a permanent that works, a searcher's own search) are answered by
//! `line_check`, so the rating agrees with whether the engine would run the line.

use crate::engine::cast::{LIKELY_IMP, WIN_IMP, parse_cost};
use crate::engine::mana::can_pay;
use crate::engine::values::has;
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::line_check as check;
use crate::state::{Game, StackKind, Step};
use crate::tag::Tag;

/// can p still win now? Not past a living opponent who can't lose (Platinum Angel, Herald of Eternal Dawn: "your
/// opponents can't win") or whose Angel's Grace holds this turn
pub(crate) fn may_win(g: &Game, p: PlayerId) -> bool {
    g.opps(p).all(|q| !g.player(q).alive || check::can_lose(g, q))
}

/// would an enters trigger of a creature of p's trigger (Elesh Norn, Mother of Machines; Hushbringer)?
pub(crate) fn etb_fires(g: &Game, p: PlayerId) -> bool {
    check::enters_work(g, p, true)
}

/// a permanent of p's named `name` that is there for a combo: not phased out and with its abilities
pub(crate) fn live_perm(g: &Game, p: PlayerId, name: &str) -> Option<PermId> {
    g.player(p)
        .perms
        .iter()
        .chain(g.player(p).lands.iter())
        .copied()
        .find(|&m| check::live(g, m) && g.perm(m).name == name)
}

/// is p's card `name` a spell on the stack that nothing has countered? (an ability is not the card it came from)
pub(crate) fn spell_on_stack(g: &Game, p: PlayerId, name: &str) -> bool {
    g.stack.iter().any(|it| {
        it.controller == p
            && it.kind == StackKind::Spell
            && !it.countered
            && it.card.is_some_and(|c| &*g.db.get(c).name == name)
    })
}

/// is Thassa's Oracle's trigger still to come or waiting? The spell or its trigger on the stack, or the Oracle that
/// entered this turn (the combo casts the exile spell with the trigger waiting)
pub(crate) fn oracle_pending(g: &Game, p: PlayerId) -> bool {
    const ORACLE: &str = "Thassa's Oracle";
    etb_fires(g, p)
        && (g
            .stack
            .iter()
            .any(|it| it.controller == p && !it.countered && it.card.is_some_and(|c| &*g.db.get(c).name == ORACLE))
            || live_perm(g, p, ORACLE).is_some_and(|m| g.perm(m).born > g.turn_enter))
}

/// how many cards p can draw now with a draw of `n` (Narset, Parter of Veils; Spirit of the Labyrinth: one a turn)
pub(crate) fn draw_cap(g: &Game, p: PlayerId, n: u32) -> u32 {
    // Notion Thief takes every draw but the draw step's: the library never empties. From an empty library the player
    // drawing picks Laboratory Maniac's replacement over the Thief's (CR 616.1), once
    let n = if crate::engine::zones::draw_stolen(g, p) {
        if !g.player(p).library.is_empty() {
            return 0;
        }
        n.min(1)
    } else {
        n
    };
    let narrowed =
        g.opps(p).any(|q| has(g, q, Tag::Narset)) || g.players.iter().any(|q| q.alive && has(g, q.id, Tag::Labyrinth));
    if !narrowed {
        return n;
    }
    let pl = g.player(p);
    let drawn = pl.draw_st == Some(g.turn_stamp()) && pl.draw_n >= 1;
    if drawn { 0 } else { n.min(1) }
}

/// instants and sorceries whose card code always draws their caster cards (no `draw` tag says so)
const CODED_DRAWS: &[(&str, u32)] = &[
    ("Brainstorm", 3),
    ("Consider", 1),
    ("Contentious Plan", 1),
    ("Gitaxian Probe", 1),
    ("Opt", 1),
    ("Ponder", 1),
    ("Preordain", 1),
    ("Reforge the Soul", 7),
    ("Repel the Darkness", 1),
    ("Serum Visions", 1),
    ("Treasure Cruise", 3),
    ("Wheel of Fortune", 7),
];

/// how many cards spell c draws its caster as it resolves
pub(crate) fn draws_of(g: &Game, c: CardId) -> u32 {
    let d = g.db.get(c);
    let tagged = d.tags.int(Tag::Draw).map(|n| n.max(0) as u32);
    tagged.unwrap_or_else(|| CODED_DRAWS.iter().find(|x| x.0 == &*d.name).map_or(0, |x| x.1))
}

/// will p have a draw step again (not under Necropotence or Solitary Confinement)?
pub(crate) fn draw_step_ahead(g: &Game, p: PlayerId) -> bool {
    !has(g, p, Tag::Necro) && !crate::cardcode::skip_draw(g, p)
}

/// what an activated draw ability needs besides its mana
#[derive(Clone, Copy)]
enum Needs {
    Nothing,
    /// other creatures to sacrifice (or tap)
    Creatures(usize),
    /// artifacts other than the source to sacrifice
    Artifacts(usize),
    /// a card in hand to discard
    Card,
    /// this much life, and more
    Life(i32),
    /// a loyalty ability: this change, at sorcery speed, once a turn
    Loyalty(i32),
}

/// Laboratory Maniac (Jace, Wielder of Mysteries) with an empty library: the win needs a draw. Now: a win; only at
/// their next draw step, a turn the opponents still have: very likely; neither: 0
pub(crate) fn draw_win(g: &Game, p: PlayerId) -> f64 {
    if draw_now(g, p) {
        WIN_IMP
    } else if draw_step_ahead(g, p) {
        LIKELY_IMP
    } else {
        0.0
    }
}

/// is there anything for Finale of Devastation (X 10 or more) to attack with: a creature of p's on the battlefield or
/// in their graveyard, or one to find in a library that has cards, and p's combat not already over
pub(crate) fn finale_has_creatures(g: &Game, p: PlayerId) -> bool {
    let pl = g.player(p);
    let creature = |c: &CardId| g.db.get(*c).creature;
    let combat_over = g.active == Some(p) && matches!(g.step, Step::Main2 | Step::End);
    !combat_over
        && (pl.perms.iter().any(|&m| g.is_creature(m) && !g.perm(m).phased)
            || pl.gy.iter().any(creature)
            || !pl.library.is_empty() && pl.deck_names.iter().any(creature))
}

/// does an opponent of p control p's searches (Opposition Agent)?
pub(crate) fn search_stolen(g: &Game, p: PlayerId) -> bool {
    crate::engine::zones::agent_for(g, p).is_some()
}

/// (permanent, mana cost, does it tap, what else): the activated abilities that draw their controller a card, for the
/// permanents in data/cards.json. Left out, and so never counted as a draw now: abilities that need counters on the
/// source (Dragon's Hoard, Tome of Legends, Staff of Compleation's life aside), energy, Foods, a named card to discard,
/// delayed draws (Mishra's and Urza's Bauble: they are the next draw), a draw given to a creature for its combat damage
/// (Herd Heirloom, Blitzball Stadium, Tamiyo's +1) or for a token's death (Jaxis), and a shuffle before the draw, which
/// never draws from an empty library (Credit Voucher). What a text also asks for is in `text_allows`
const DRAWS: &[(&str, &str, bool, Needs)] = {
    use Needs::{Artifacts, Card, Creatures, Life, Loyalty, Nothing};
    &[
        ("Aether Spellbomb", "1", false, Nothing),
        ("Arcanis the Omnipotent", "", true, Nothing),
        ("Attunement", "", false, Nothing),
        ("Azami, Lady of Scrolls", "", false, Nothing),
        ("Ayara, First of Locthwain", "", true, Creatures(1)),
        ("Bag of Holding", "2", true, Nothing),
        ("Black Panther, Wakandan King", "3", false, Nothing),
        ("Biomechan Engineer", "8", false, Nothing),
        ("Bonders' Enclave", "3", true, Nothing),
        ("Carnage Altar", "3", false, Creatures(1)),
        ("Castle Locthwain", "1BB", true, Nothing),
        ("Collector's Vault", "2", true, Nothing),
        ("Commissar Severina Raine", "2", false, Creatures(1)),
        ("Commander's Sphere", "", false, Nothing),
        ("Cryptbreaker", "", false, Nothing),
        ("Currency Converter", "2", true, Nothing),
        ("Desolate Lighthouse", "1UR", true, Nothing),
        ("Diary of Dreams", "5", true, Nothing), // ({1} less for each page counter: `usable`)
        ("Dockside Chef", "1B", false, Nothing),
        ("Doctor Doom, Unrivaled", "", true, Nothing),
        ("Endbringer", "CC", true, Nothing),
        ("Endless Atlas", "2", true, Nothing),
        ("Faerie Mastermind", "3U", false, Nothing),
        ("Geier Reach Sanitarium", "2", true, Nothing),
        ("Gleaming Splendor", "2W", false, Nothing),
        ("Hedron Archive", "2", true, Nothing),
        ("Horizon Canopy", "1", true, Nothing),
        ("Idol of Oblivion", "", true, Nothing),
        ("Infernal Tribute", "2", false, Nothing),
        ("Kitsa, Otterball Elite", "", true, Nothing),
        ("Loran of the Third Path", "", true, Nothing),
        ("Mazemind Tome", "2", true, Nothing),
        ("Mikokoro, Center of the Sea", "2", true, Nothing),
        ("Minas Tirith", "1W", true, Nothing),
        ("Mind Stone", "1", true, Nothing),
        ("Niv-Mizzet, the Firemind", "", true, Nothing),
        ("Otherworld Atlas", "", true, Nothing),
        ("Priest of Forgotten Gods", "", true, Creatures(2)),
        ("Relic of Sauron", "3", true, Nothing),
        ("Rummaging Goblin", "", true, Card),
        ("Sai, Master Thopterist", "1U", false, Artifacts(2)),
        ("Sensei's Divining Top", "", true, Nothing),
        ("Shorikai, Genesis Engine", "1", true, Nothing),
        ("Silent Clearing", "1", true, Nothing),
        ("Skullport Merchant", "1B", false, Nothing),
        ("Soul-Guide Lantern", "1", true, Nothing),
        ("Spectral Sailor", "3U", false, Nothing),
        ("Sphinx's Tutelage", "5U", false, Nothing),
        ("Staff of Compleation", "", true, Life(4)),
        ("Staff of Domination", "5", true, Nothing),
        ("Stiltzkin, Moogle Merchant", "2", true, Nothing),
        ("Sunbaked Canyon", "1", true, Nothing),
        ("Temple Bell", "", true, Nothing),
        ("The One Ring", "", true, Nothing),
        ("Thrasios, Triton Hero", "4", false, Nothing),
        ("Triskaidekaphile", "3U", false, Nothing),
        ("Urza's Blueprints", "", true, Nothing),
        ("Urza's Tome", "3", true, Nothing),
        ("Urza, Powerstone Prodigy", "1", true, Nothing),
        ("Vampiric Rites", "1B", false, Creatures(1)),
        ("Vexing Bauble", "1", true, Nothing),
        ("Vohar, Vodalian Desecrator", "", true, Nothing),
        ("War Room", "3", true, Nothing),
        ("Waterlogged Grove", "1", true, Nothing),
        ("Yawgmoth's Bargain", "", false, Life(1)),
        ("Yawgmoth, Thran Physician", "", false, Creatures(1)),
        ("Jace, Wielder of Mysteries", "", false, Loyalty(1)),
        ("Jace, the Mind Sculptor", "", false, Loyalty(0)),
        ("Kaito Shizuki", "", false, Loyalty(1)),
        ("Kaito, Bane of Nightmares", "", false, Loyalty(0)),
        ("Lord Windgrace", "", false, Loyalty(2)),
        ("Mordenkainen", "", false, Loyalty(2)),
        ("Nicol Bolas, Dragon-God", "", false, Loyalty(1)),
        ("Sarkhan Unbroken", "", false, Loyalty(1)),
        ("Tamiyo, Field Researcher", "", false, Loyalty(-7)),
        ("Teferi, Hero of Dominaria", "", false, Loyalty(1)),
        ("Teferi, Master of Time", "", false, Loyalty(1)),
        ("Teferi, Time Raveler", "", false, Loyalty(-3)),
        ("Vraska, Betrayal's Sting", "", false, Loyalty(0)),
        ("Vraska, Golgari Queen", "", false, Loyalty(2)),
    ]
};

/// can p make themself draw a card now, or as soon as the spell being judged resolves? Counted: a draw spell of theirs
/// still on the stack under it, and a permanent's activated draw ability (`DRAWS`) whose costs they can pay (untapped,
/// mana open, a loyalty ability only on their own turn with the loyalty and no activation yet). Not counted: anything
/// in their hand, and triggered draws
pub(crate) fn draw_now(g: &Game, p: PlayerId) -> bool {
    if draw_cap(g, p, 1) == 0 {
        return false;
    }
    let spell = g.stack.iter().any(|it| {
        it.controller == p
            && it.kind == StackKind::Spell
            && !it.countered
            && it.card.is_some_and(|c| draws_of(g, c) > 0)
    });
    spell || DRAWS.iter().any(|&(name, cost, tap, needs)| usable(g, p, name, cost, tap, needs))
}

fn usable(g: &Game, p: PlayerId, name: &str, cost: &str, tap: bool, needs: Needs) -> bool {
    let Some(m) = live_perm(g, p, name) else { return false };
    let x = g.perm(m);
    if !check::works(g, p, m) {
        return false;
    }
    if tap && (x.tapped || crate::engine::combat::tap_sick(g, m)) {
        return false;
    }
    let others = |ok: &dyn Fn(PermId) -> bool| {
        g.player(p).perms.iter().filter(|&&o| o != m && !g.perm(o).phased && ok(o)).count()
    };
    let met = match needs {
        Needs::Nothing => true,
        Needs::Creatures(n) => others(&|o| g.is_creature(o)) >= n,
        Needs::Artifacts(n) => others(&|o| crate::engine::values::has_type(g, o, "artifact")) >= n,
        Needs::Card => !g.player(p).hand.is_empty(),
        Needs::Life(n) => g.player(p).life > n,
        Needs::Loyalty(d) => {
            g.active == Some(p)
                && matches!(g.step, Step::Main1 | Step::Main2)
                && x.loyalty_used != Some(g.turn_stamp())
                && x.loyalty.unwrap_or(0) + d >= 0
        }
    };
    let (mut generic, pips) = parse_cost(cost);
    if name == "Diary of Dreams" {
        generic = generic.saturating_sub(crate::impls::sheoldred::pages(g, m).max(0) as u32);
    }
    met && text_allows(g, p, name, m) && ((generic == 0 && pips.is_empty()) || can_pay(g, p, generic, &pips, false))
}

/// the other conditions printed on the `DRAWS` abilities: without them the ability draws nothing
fn text_allows(g: &Game, p: PlayerId, name: &str, src: PermId) -> bool {
    let pl = g.player(p);
    // another permanent of p's, a land and a Food, Clue or Treasure among them
    let another = || {
        pl.perms.iter().chain(&pl.lands).any(|&o| o != src && !g.perm(o).phased)
            || crate::engine::values::artifact_tokens(g, p) > 0
    };
    match name {
        "Ayara, First of Locthwain" => pl.perms.iter().any(|&o| {
            o != src && !g.perm(o).phased && g.is_creature(o) && crate::engine::values::colors_of(g, o).has('B')
        }),
        "Bonders' Enclave" => {
            pl.perms.iter().any(|&o| !g.perm(o).phased && g.is_creature(o) && crate::engine::values::epow(g, o) >= 4)
        }
        "Black Panther, Wakandan King" => crate::impls::trostani_panther::can_move(g, p, src),
        "Cryptbreaker" => crate::impls::gix_outlets::zombies(g, p).len() >= 3,
        // "another creature or a Treasure"
        "Skullport Merchant" => {
            pl.treasures > 0 || pl.perms.iter().any(|&o| o != src && !g.perm(o).phased && g.is_creature(o))
        }
        // "pay life equal to the number of colors in your commanders' color identity"
        "War Room" => pl.life > pl.ident.count() as i32,
        "Endless Atlas" => crate::impls::karn_engines::atlas_ready(g, p),
        "Idol of Oblivion" => pl.tok_made.0 == Some(g.turn_stamp()) && pl.tok_made.1 > 0,
        "Kaito, Bane of Nightmares" => g.opps(p).any(|q| crate::impls::yshtola::lost_this_turn(g, q) > 0),
        "Minas Tirith" => crate::impls::yoshimaru_cards::attacked_with_two(g, p),
        "Otherworld Atlas" => g.perm(src).data.int(crate::state::DataKey::Charge) > 0,
        "Stiltzkin, Moogle Merchant" => another() && g.opps(p).next().is_some(),
        "Vraska, Golgari Queen" => another(),
        _ => true,
    }
}
