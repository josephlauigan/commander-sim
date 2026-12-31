//! CR 601.2c for the instants and sorceries card code carries out: is there anything for the targets the card must have?
//! A card is listed by name with what its words need. "Up to", "any number of", "X target" and "target player" always
//! have a legal choice, and so does a modal spell with a mode like that: those cards are not listed. Cards whose targets
//! the engine already knows (the slotted table, the compiled abilities, the removal tags) are asked there.

use crate::cards::{CardDef, Types};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Game, StackKind};
use crate::tag::Tag;

/// May p cast card c, as far as the targets it must have go? None: this module does not list the card.
pub(crate) fn has_targets(g: &Game, p: PlayerId, c: CardId) -> Option<bool> {
    let d = g.db.get(c);
    let colors = d.colors;
    let on_board = || g.players.iter().filter(|q| q.alive).flat_map(|q| q.perms.iter().chain(q.lands.iter()).copied());
    // a permanent or land p may target that the words take
    let perm =
        |ok: &dyn Fn(PermId) -> bool| on_board().any(|m| crate::engine::values::may_target(g, p, colors, m) && ok(m));
    let mine = |m: PermId| g.player(p).perms.contains(&m) || g.player(p).lands.contains(&m);
    let creature = |m: PermId| g.is_creature(m);
    let ty = |m: PermId, t: Types| crate::engine::values::ptypes(g, m).has(t);
    let artifact = |m: PermId| ty(m, Types::ARTIFACT);
    let walker = |m: PermId| ty(m, Types::PLANESWALKER);
    let land = |m: PermId| g.player(g.perm(m).owner).lands.contains(&m);
    let black = |m: PermId| crate::engine::values::colors_of(g, m).has('B');
    let opponent = || g.opps(p).any(|q| crate::engine::values::may_target_player(g, p, q, colors));
    // a spell or ability on the stack, and a spell of a kind
    let stack = || g.stack.iter().any(|x| !x.countered);
    let spell = |ok: &dyn Fn(&CardDef) -> bool| {
        g.stack.iter().any(|x| !x.countered && x.card.is_some_and(|s| ok(g.db.get(s))) && x.kind == StackKind::Spell)
    };
    let counterable = || g.stack.iter().any(|x| !x.countered && crate::engine::stack::counter_ok_item(g, p, c, x));
    // cards in p's own graveyard (not the spell itself, cast from there), and in anybody's
    let own = |ok: &dyn Fn(&CardDef) -> bool| g.player(p).gy.iter().filter(|&&x| x != c && ok(g.db.get(x))).count();
    let any_gy = |ok: &dyn Fn(&CardDef) -> bool| {
        g.players.iter().filter(|q| q.alive).any(|q| q.gy.iter().any(|&x| x != c && ok(g.db.get(x))))
    };
    let dead = |mv: u32| own(&|x| x.creature && x.cmc <= mv) > 0;
    let spellish = |x: &CardDef| x.instant || x.sorcery;

    Some(match &*d.name {
        // a creature
        "Act of Treason"
        | "Ancestral Anger"
        | "Barrel Down Sokenzan"
        | "Blazing Crescendo"
        | "Bulk Up"
        | "Cut Propulsion"
        | "Dark Endurance"
        | "Defile"
        | "Dizzy Spell"
        | "Drown in Ichor"
        | "Efflorescence"
        | "Feign Death"
        | "Fleeting Distraction"
        | "Galadriel's Dismissal"
        | "Heat Shimmer"
        | "Incite"
        | "Into the Fray"
        | "Kaervek's Purge"
        | "Legolas's Quick Reflexes"
        | "Locust Spray"
        | "Malakir Rebirth // Malakir Mire"
        | "Monstrous Rage"
        | "New Blood"
        | "Predictive Preparations"
        | "Presumed Dead"
        | "Rapier Wit"
        | "Run Behind"
        | "Seize the Day"
        | "Slip Out the Back"
        | "Take Up the Shield"
        | "Tragic Slip"
        | "Undying Malice"
        | "Wither and Bloom" => perm(&creature),
        "Lethal Throwdown" => perm(&|m| creature(m) || walker(m)),
        "Apostle's Blessing" | "Molten Duplication" => perm(&|m| mine(m) && (creature(m) || artifact(m))),
        "Loran's Escape" => perm(&|m| creature(m) || artifact(m)),
        "Cackling Counterpart"
        | "Daydream"
        | "Echocasting Symposium"
        | "Electroduplicate"
        | "Ephemerate"
        | "Gods Willing"
        | "Heroic Sacrifice"
        | "Hunter's Insight"
        | "Primal Might"
        | "Royal Treatment"
        | "Snakeskin Veil" => perm(&|m| mine(m) && creature(m)),
        "Ray of Command" => perm(&|m| !mine(m) && creature(m)),
        "Awaken the Inferno" => perm(&|m| !mine(m) && (creature(m) || walker(m))),
        "Ritual of the Machine" => perm(&|m| creature(m) && !artifact(m) && !black(m)),
        "Skulduggery" => perm(&|m| mine(m) && creature(m)) && perm(&|m| !mine(m) && creature(m)),
        "Magnetic Theft" => perm(&creature) && perm(&|m| crate::impls::cloud::is_equipment(g, m)),
        "Gideon's Reproach" | "Judge Unworthy" | "Razorgrass Ambush // Razorgrass Field" => perm(&|m| {
            creature(m) && (g.in_combat.contains(&m) || !g.in_combat.is_empty() && g.blocking.contains(&m))
        }),
        // (an unblocked attacker, so only once blockers are declared)
        "Curtain of Light" => perm(&|m| creature(m) && g.unblocked.contains(&m)),
        // a permanent
        "Blacksmith's Skill" | "Emerald Charm" | "Flash Photography" => perm(&|_| true),
        "Donate" | "Tamiyo's Safekeeping" => perm(&mine),
        "Flicker" => perm(&|m| !g.perm(m).token),
        "Relm's Sketching" => perm(&|m| creature(m) || artifact(m) || land(m)),
        "Sundering Eruption // Volcanic Fissure" => perm(&land),
        // an opponent
        "Bribery"
        | "Cornered by Black Mages"
        | "Cruel Edict"
        | "Dissection Practice"
        | "End of the Hunt"
        | "Gifts Ungiven"
        | "Invoke Despair"
        | "Praetor's Grasp"
        | "Secret Rendezvous"
        | "Tithe" => opponent(),
        "You Find Some Prisoners" => opponent() || perm(&artifact),
        // something on the stack
        "Bolt Bend" | "Deflecting Swat" | "Imp's Mischief" | "Misdirection" | "Not of This World"
        | "Redirect Lightning" | "Return the Favor" | "Ricochet Trap" => stack(),
        "Commandeer" => spell(&|x| !x.creature),
        "Twincast" | "Flare of Duplication" => spell(&spellish),
        "Sudden Substitution" => spell(&|x| !x.creature) && perm(&creature),
        "Louisoix's Sacrifice" => {
            stack() && (counterable() || g.stack.iter().any(|x| !x.countered && x.card.is_none()))
        }
        "Untimely Malfunction" => stack() || perm(&|m| artifact(m) || creature(m)),
        "Amazing Acrobatics" | "Icy Reception" => counterable() || perm(&creature),
        // (with a mana value no more than the cards in its controller's graveyard)
        "Drown in the Loch" => {
            let within = |x: &CardDef, q: PlayerId| x.cmc as usize <= g.player(q).gy.len();
            g.stack.iter().any(|x| {
                !x.countered && x.kind == StackKind::Spell && x.card.is_some_and(|s| within(g.db.get(s), x.controller))
            }) || perm(&|m| {
                creature(m) && crate::engine::values::mv_of(g, m) as usize <= g.player(g.perm(m).owner).gy.len()
            })
        }
        "Pyroblast" | "Red Elemental Blast" => {
            counterable() || perm(&|m| crate::engine::values::colors_of(g, m).has('U'))
        }
        "Sink into Stupor // Soporific Springs" => {
            g.stack.iter().any(|x| !x.countered && x.kind == StackKind::Spell && x.card.is_some() && x.controller != p)
                || perm(&|m| !mine(m) && !land(m))
        }
        "Sudden Setback" => spell(&|_| true) || perm(&|m| !land(m)),
        "Spite // Malice" => counterable() || perm(&|m| creature(m) && !black(m)),
        // a card in a graveyard
        "Dread Return"
        | "Evil Reawakened"
        | "Defy Death"
        | "Heroic Return"
        | "It Doesn't Add Up"
        | "Return Upon the Tide"
        | "Unburial Rites"
        | "Unfinished Business"
        | "Zombify" => own(&|x| x.creature) > 0,
        "Persist" => own(&|x| x.creature && !x.tag(Tag::Leg)) > 0,
        "Call a Surprise Witness" | "Helping Hand" | "Unearth" => dead(3),
        "Recommission" => own(&|x| (x.creature || x.types.has(Types::ARTIFACT)) && x.cmc <= 3) > 0,
        "Sevinne's Reclamation" => own(&|x| (x.perm || x.land) && x.cmc <= 3) > 0,
        "Rewrite Regrets" => own(&|x| (x.creature || x.types.has(Types::PLANESWALKER)) && x.cmc <= 6) > 0,
        "Argivian Restoration" => own(&|x| x.types.has(Types::ARTIFACT)) > 0,
        "Victimize" => own(&|x| x.creature) >= 2,
        "Flashback" => own(&spellish) > 0,
        "Reanimate" => any_gy(&|x| x.creature),
        "Noxious Revival" => any_gy(&|_| true),
        "Reenact the Crime" => {
            crate::impls::mine::gy_this_turn(g).iter().any(|&(x, _)| x != c && !g.db.get(x).land)
        }
        "Glorious Decay" => {
            perm(&|m| artifact(m) || creature(m) && (g.perm(m).fly || crate::dsl::has_kw(g, m, "flying")))
                || any_gy(&|_| true)
        }
        // a counterspell with no other mode: a spell it can counter
        _ if d.tag(Tag::Ctr) && !d.perm && !HAS_A_FREE_MODE.contains(&&*d.name) => counterable(),
        _ => return None,
    })
}

/// An overload card that can only be cast for its targets (a copy, which has no cost to overload): is there none?
pub(crate) fn overload_target_missing(g: &Game, p: PlayerId, c: CardId) -> bool {
    let d = g.db.get(c);
    let theirs = |ok: &dyn Fn(PermId) -> bool| {
        g.opps(p)
            .flat_map(|q| g.player(q).perms.iter().copied())
            .any(|m| ok(m) && crate::engine::values::may_target(g, p, d.colors, m))
    };
    match &*d.name {
        "Cyclonic Rift" => !theirs(&|m| !g.player(g.perm(m).owner).lands.contains(&m)),
        "Winds of Abandon" => !theirs(&|m| g.is_creature(m)),
        "Vandalblast" => {
            let artifact = |m| crate::engine::values::ptypes(g, m).has(Types::ARTIFACT);
            !theirs(&artifact) && !g.opps(p).any(|q| g.player(q).lands.iter().any(|&m| artifact(m)))
        }
        "Mizzix's Mastery" => !g.player(p).gy.iter().any(|&x| x != c && (g.db.get(x).instant || g.db.get(x).sorcery)),
        _ => false,
    }
}

/// counterspells with a mode, or a number of targets, that needs nothing on the stack
const HAS_A_FREE_MODE: [&str; 6] = [
    "Cryptic Command",
    "Fatehold Charm",
    "Mindbreak Trap",
    "Mystic Confluence",
    "Phantom Interference",
    "Warping Wail",
];
