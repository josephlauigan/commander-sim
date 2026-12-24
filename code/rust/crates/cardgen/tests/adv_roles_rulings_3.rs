//! Adversarial review of role rulings 21 and 22 (commit 48ce010c8). Every row is a real card with its real Oracle text;
//! roles come from the rules alone (no hand patches).
//!
//! The `fails_*` tests are known gaps, ignored: they fail, and the cards in them were already wrong at the parent
//! 32c9a3406; each says why above it.

use cardgen::knowledge::{Card, Index};
use cardgen::roles::{Assignment, Classifier};
use std::sync::OnceLock;

const ORACLE: &str = r###"{"meta":{"schema":1,"bulk_updated_at":"2026-12-23T10:02:10+00:00"},"cards":[
{"name":"Kill Switch","mana_cost":"{3}","cmc":3.0,"type_line":"Artifact","oracle_text":"{2}, {T}: Tap all other artifacts. They don't untap during their controllers' untap steps for as long as this artifact remains tapped.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"0cd5eef6-6830-4c6d-8578-2726900c39a5"},
{"name":"Icefall Regent","mana_cost":"{3}{U}{U}","cmc":5.0,"type_line":"Creature — Dragon","oracle_text":"Flying\nWhen this creature enters, tap target creature an opponent controls. That creature doesn't untap during its controller's untap step for as long as you control this creature.\nSpells your opponents cast that target this creature cost {2} more to cast.","power":"4","toughness":"3","colors":["U"],"color_identity":["U"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"0cf18002-1bbe-40b3-ae15-fa51e61e9391"},
{"name":"Origin of Iron Man","mana_cost":"{4}{U}","cmc":5.0,"type_line":"Enchantment — Saga","oracle_text":"(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI — Tap up to one target creature. It doesn't untap during its controller's untap step for as long as this Saga remains on the battlefield.\nII — Draw two cards.\nIII — You may put an artifact card with mana value 5 or less from your hand onto the battlefield.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"saga","legalities":{"commander":"legal"},"oracle_id":"6abb489e-cc62-42d7-b898-3e5095037e75"},
{"name":"Tidebinder Mage","mana_cost":"{U}{U}","cmc":2.0,"type_line":"Creature — Merfolk Wizard","oracle_text":"When this creature enters, tap target red or green creature an opponent controls. That creature doesn't untap during its controller's untap step for as long as you control this creature.","power":"2","toughness":"2","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f881378b-b539-4ea8-981d-e01ee82af105"},
{"name":"Dungeon Geists","mana_cost":"{2}{U}{U}","cmc":4.0,"type_line":"Creature — Spirit","oracle_text":"Flying\nWhen this creature enters, tap target creature an opponent controls. That creature doesn't untap during its controller's untap step for as long as you control this creature.","power":"3","toughness":"3","colors":["U"],"color_identity":["U"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"ab5ebae2-cd77-4a7d-a93b-8042cd486429"},
{"name":"Spore Cloud","mana_cost":"{1}{G}{G}","cmc":3.0,"type_line":"Instant","oracle_text":"Tap all blocking creatures. Prevent all combat damage that would be dealt this turn. Each attacking creature and each blocking creature doesn't untap during its controller's next untap step.","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"36d55084-4696-4d16-ab3a-b00f1456603f"},
{"name":"Juvenile Mist Dragon","mana_cost":"{3}{U}{U}","cmc":5.0,"type_line":"Creature — Dragon","oracle_text":"Flying\nConfounding Clouds — When this creature enters, for each opponent, tap up to one target creature that player controls. Each of those creatures doesn't untap during its controller's next untap step.","power":"4","toughness":"3","colors":["U"],"color_identity":["U"],"keywords":["Flying","Confounding Clouds"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"c6867301-296c-4840-aad4-1ad8345c091c"},
{"name":"Purgatory","mana_cost":"{2}{W}{B}","cmc":4.0,"type_line":"Enchantment","oracle_text":"Whenever a nontoken creature is put into your graveyard from the battlefield, exile that card.\nAt the beginning of your upkeep, you may pay {4} and 2 life. If you do, return a card exiled with this enchantment to the battlefield.","colors":["B","W"],"color_identity":["B","W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"2fb8e100-58a1-4dc6-bc38-ad7f115e3e46"},
{"name":"Feather, the Redeemed","mana_cost":"{R}{W}{W}","cmc":3.0,"type_line":"Legendary Creature — Angel","oracle_text":"Flying\nWhenever you cast an instant or sorcery spell that targets a creature you control, exile that card instead of putting it into your graveyard as it resolves. If you do, return it to your hand at the beginning of the next end step.","power":"3","toughness":"4","colors":["R","W"],"color_identity":["R","W"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"aa219936-661b-4ccb-8741-78b70cff2b1a"},
{"name":"Grolnok, the Omnivore","mana_cost":"{2}{G}{U}","cmc":4.0,"type_line":"Legendary Creature — Frog","oracle_text":"Whenever a Frog you control attacks, mill three cards.\nWhenever a permanent card is put into your graveyard from your library, exile it with a croak counter on it.\nYou may play lands and cast spells from among cards you own in exile with croak counters on them.","power":"3","toughness":"3","colors":["G","U"],"color_identity":["G","U"],"keywords":["Mill"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"53029460-50a0-4934-8fa9-0271517cd5d0"},
{"name":"Staggershock","mana_cost":"{2}{R}","cmc":3.0,"type_line":"Instant","oracle_text":"Staggershock deals 2 damage to any target.\nRebound (If you cast this spell from your hand, exile it as it resolves. At the beginning of your next upkeep, you may cast this card from exile without paying its mana cost.)","colors":["R"],"color_identity":["R"],"keywords":["Rebound"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"056c3b7d-b603-40b8-8404-18c2eb7e7129"},
{"name":"Ojer Pakpatiq, Deepest Epoch // Temple of Cyclical Time","cmc":4.0,"type_line":"Legendary Creature — God // Land","color_identity":["U"],"keywords":["Flying","Transform"],"produced_mana":["U"],"layout":"transform","legalities":{"commander":"legal"},"oracle_id":"34ef174e-1b3d-43d5-9f72-3d35befbdd7f","card_faces":[{"name":"Ojer Pakpatiq, Deepest Epoch","mana_cost":"{2}{U}{U}","type_line":"Legendary Creature — God","oracle_text":"Flying\nWhenever you cast an instant spell from your hand, it gains rebound. (Exile it as it resolves. At the beginning of your next upkeep, you may cast it from exile without paying its mana cost.)\nWhen Ojer Pakpatiq dies, return it to the battlefield tapped and transformed under its owner's control with three time counters on it.","power":"4","toughness":"3","colors":["U"]},{"name":"Temple of Cyclical Time","mana_cost":"","type_line":"Land","oracle_text":"(Transforms from Ojer Pakpatiq, Deepest Epoch.)\n{T}: Add {U}. Remove a time counter from this land.\n{2}{U}, {T}: Transform this land. Activate only if it has no time counters on it and only as a sorcery.","colors":[]}]},
{"name":"River Song's Diary","mana_cost":"{3}","cmc":3.0,"type_line":"Artifact — Book","oracle_text":"Imprint — Whenever a player casts an instant or sorcery spell from their hand, exile it instead of putting it into a graveyard as it resolves.\nAt the beginning of your upkeep, if there are four or more cards exiled with this artifact, choose one of them at random. You may cast it without paying its mana cost.","colors":[],"color_identity":[],"keywords":["Imprint"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"60a63eb4-b0f7-4930-9bf6-afd42261d4d0"},
{"name":"Planar Void","mana_cost":"{B}","cmc":1.0,"type_line":"Enchantment","oracle_text":"Whenever another card is put into a graveyard from anywhere, exile that card.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"994e27e1-0bff-47c9-a1e6-b9e3ae4ffb1e"},
{"name":"Leyline of the Void","mana_cost":"{2}{B}{B}","cmc":4.0,"type_line":"Enchantment","oracle_text":"If this card is in your opening hand, you may begin the game with it on the battlefield.\nIf a card would be put into an opponent's graveyard from anywhere, exile it instead.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f4e32fc1-1b8d-441e-8e76-71f19f98e925"},
{"name":"The Darkness Crystal","mana_cost":"{2}{B}{B}","cmc":4.0,"type_line":"Legendary Artifact","oracle_text":"Black spells you cast cost {1} less to cast.\nIf a nontoken creature an opponent controls would die, instead exile it and you gain 2 life.\n{4}{B}{B}, {T}: Put target creature card exiled with The Darkness Crystal onto the battlefield tapped under your control with two additional +1/+1 counters on it.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"660f370a-b25b-4ea5-b765-7abf96899c1c"},
{"name":"Koh, the Face Stealer","mana_cost":"{4}{B}{B}","cmc":6.0,"type_line":"Legendary Creature — Shapeshifter Spirit","oracle_text":"When Koh enters, exile up to one other target creature.\nWhenever another nontoken creature dies, you may exile it.\nPay 1 life: Choose a creature card exiled with Koh.\nKoh has all activated and triggered abilities of the last chosen card.","power":"6","toughness":"6","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"2bbb33e3-7d03-457c-92bb-b0c943615fa1"},
{"name":"Patron of the Vein","mana_cost":"{4}{B}{B}","cmc":6.0,"type_line":"Creature — Vampire Shaman","oracle_text":"Flying\nWhen this creature enters, destroy target creature an opponent controls.\nWhenever a creature an opponent controls dies, exile it and put a +1/+1 counter on each Vampire you control.","power":"4","toughness":"4","colors":["B"],"color_identity":["B"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8dbc8fdb-36ce-4f30-b679-9c2029fcd9c6"},
{"name":"Merchant Raiders","mana_cost":"{3}{U}","cmc":4.0,"type_line":"Creature — Human Pirate","oracle_text":"Whenever this creature or another Pirate you control enters, tap up to one target creature. That creature doesn't untap during its controller's untap step for as long as you control this creature.","power":"2","toughness":"4","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8b388331-eaa7-41aa-99de-4451e51cb221"},
{"name":"Ty Lee, Chi Blocker","mana_cost":"{2}{U}","cmc":3.0,"type_line":"Legendary Creature — Human Performer Ally","oracle_text":"Flash\nProwess (Whenever you cast a noncreature spell, this creature gets +1/+1 until end of turn.)\nWhen Ty Lee enters, tap up to one target creature. It doesn't untap during its controller's untap step for as long as you control Ty Lee.","power":"2","toughness":"1","colors":["U"],"color_identity":["U"],"keywords":["Prowess","Flash"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"081ad4e3-cda3-41cc-890f-412611dc9ea0"},
{"name":"Shipbreaker Kraken","mana_cost":"{4}{U}{U}","cmc":6.0,"type_line":"Creature — Kraken","oracle_text":"{6}{U}{U}: Monstrosity 4. (If this creature isn't monstrous, put four +1/+1 counters on it and it becomes monstrous.)\nWhen this creature becomes monstrous, tap up to four target creatures. Those creatures don't untap during their controllers' untap steps for as long as you control this creature.","power":"6","toughness":"6","colors":["U"],"color_identity":["U"],"keywords":["Monstrosity"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"dda7a088-61e3-4c47-b9e0-529fc047f77e"},
{"name":"Giant Oyster","mana_cost":"{2}{U}{U}","cmc":4.0,"type_line":"Creature — Oyster","oracle_text":"You may choose not to untap this creature during your untap step.\n{T}: For as long as this creature remains tapped, target tapped creature doesn't untap during its controller's untap step, and at the beginning of each of your draw steps, put a -1/-1 counter on that creature. When this creature leaves the battlefield or becomes untapped, remove all -1/-1 counters from the creature.","power":"0","toughness":"3","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"062b4d84-5ba3-417b-b8e1-65afce7b05e3"},
{"name":"Mindbender Spores","mana_cost":"{2}{G}","cmc":3.0,"type_line":"Creature — Fungus Wall","oracle_text":"Defender (This creature can't attack.)\nFlying\nWhenever this creature blocks a creature, put four fungus counters on that creature. The creature gains \"This creature doesn't untap during your untap step if it has a fungus counter on it\" and \"At the beginning of your upkeep, remove a fungus counter from this creature.\"","power":"0","toughness":"1","colors":["G"],"color_identity":["G"],"keywords":["Flying","Defender"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"0e3b7ec1-3760-4ac4-81ef-1ab389392f1b"},
{"name":"Freyalise's Winds","mana_cost":"{2}{G}{G}","cmc":4.0,"type_line":"Enchantment","oracle_text":"Whenever a permanent becomes tapped, put a wind counter on it.\nIf a permanent with a wind counter on it would untap during its controller's untap step, remove all wind counters from it instead.","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"ffeb792a-6df0-46c1-badc-4deb857f7d48"},
{"name":"Spider-Woman, Secret Agent","mana_cost":"{3}{W/U}","cmc":4.0,"type_line":"Legendary Creature — Spider Human Spy Hero","oracle_text":"Flash\nWhen Spider-Woman enters, tap target creature an opponent controls. That creature can't become untapped for as long as you control Spider-Woman.","power":"1","toughness":"4","colors":["U","W"],"color_identity":["U","W"],"keywords":["Flash"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"04e53f36-9f16-4678-9caf-9afda85f76b4"},
{"name":"Kalitas, Traitor of Ghet","mana_cost":"{2}{B}{B}","cmc":4.0,"type_line":"Legendary Creature — Vampire Warrior","oracle_text":"Lifelink\nIf a nontoken creature an opponent controls would die, instead exile that card and create a 2/2 black Zombie creature token.\n{2}{B}, Sacrifice another Vampire or Zombie: Put two +1/+1 counters on Kalitas.","power":"3","toughness":"4","colors":["B"],"color_identity":["B"],"keywords":["Lifelink"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"e1cfd1cb-44a5-429f-a5c1-e6d29bad1c71"},
{"name":"Garruk, Veiled Butcher","mana_cost":"{3}{B}{B}","cmc":5.0,"type_line":"Legendary Planeswalker — Garruk","oracle_text":"If a creature an opponent controls would die, exile it instead.\n+2: Up to one target creature gets -4/-1 until your next turn.\n−2: Each player sacrifices a creature of their choice. If you sacrificed a creature this way, create a 4/4 green Beast creature token with trample.\n−3: Each opponent discards two cards. For each opponent who didn't discard two nonland cards this way, you draw a card.","loyalty":"5","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"4a6972fe-348a-4a19-a1d0-bdf8f1f9c792"},
{"name":"Valentin, Dean of the Vein // Lisette, Dean of the Root","cmc":1.0,"type_line":"Legendary Creature — Vampire Warlock // Legendary Creature — Human Druid","color_identity":["B","G"],"keywords":["Lifelink","Menace"],"layout":"modal_dfc","legalities":{"commander":"legal"},"oracle_id":"6e1aa07a-5d9b-4daf-8dc4-c1717360855f","card_faces":[{"name":"Valentin, Dean of the Vein","mana_cost":"{B}","type_line":"Legendary Creature — Vampire Warlock","oracle_text":"Menace, lifelink\nIf a nontoken creature an opponent controls would die, exile it instead. When you do, you may pay {2}. If you do, create a 1/1 black and green Pest creature token with \"When this token dies, you gain 1 life.\"","power":"1","toughness":"1","colors":["B"]},{"name":"Lisette, Dean of the Root","mana_cost":"{2}{G}{G}","type_line":"Legendary Creature — Human Druid","oracle_text":"Whenever you gain life, you may pay {1}. If you do, put a +1/+1 counter on each creature you control and those creatures gain trample until end of turn.","power":"4","toughness":"4","colors":["G"]}]},
{"name":"Niv-Mizzet's Diary","mana_cost":"{3}{U}{R}","cmc":5.0,"type_line":"Artifact — Book","oracle_text":"Imprint — Whenever a player casts an instant or sorcery spell, exile it as it resolves.\nAt the beginning of your upkeep, you may copy an imprinted card and cast the copy without paying its mana cost. It can't cause you to take extra turns. Then, if there are three or more cards imprinted on this artifact, sacrifice it and create a token that's a copy of Niv-Mizzet, the Firemind.","colors":["R","U"],"color_identity":["R","U"],"keywords":["Imprint"],"layout":"normal","legalities":{"commander":"not_legal"},"oracle_id":"25b8f23b-9bea-4912-bd0a-88a1f8390bf4"}
]}"###;

fn index() -> &'static Index {
    static INDEX: OnceLock<Index> = OnceLock::new();
    INDEX.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("cardgen-adv-roles-rulings-3-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("oracle.json"), ORACLE).unwrap();
        let index = Index::load(&dir.join("oracle.json")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        index
    })
}

fn classify(name: &str) -> Assignment {
    static CLASSIFIER: OnceLock<Classifier> = OnceLock::new();
    let card: &Card = index().cards.iter().find(|c| c.raw.name.split(" // ").next() == Some(name)).expect(name);
    CLASSIFIER.get_or_init(|| Classifier::new().unwrap()).classify(card).unwrap()
}

/// Each row: a card, the roles it must have and the roles it must not have (space separated). Reports every bad row.
fn check(rows: &[(&str, &str, &str)]) {
    let mut bad = vec![];
    for (name, must, must_not) in rows {
        let roles = classify(name).roles;
        let has = |role: &str| roles.iter().any(|r| r == role);
        if !must.split_whitespace().all(has) || must_not.split_whitespace().any(has) {
            bad.push(format!("{name}: {roles:?}, expected [{must}] and not [{must_not}]"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Ruling 21: a lasting freeze that happens once (on entering, or a Saga's one chapter) stays `removal` only.
#[test]
fn near_misses_of_ruling_21() {
    check(&[
        ("Dungeon Geists", "removal", "stax"),
        ("Tidebinder Mage", "removal", "stax"),
        ("Origin of Iron Man", "removal", "stax"),
        // `stax` here comes from its tax line, not from the freeze on entering.
        ("Icefall Regent", "removal stax", ""),
        ("Kill Switch", "stax", ""),
    ]);
    assert_eq!(classify("Icefall Regent").evidence["stax"].line, Some(2));
}

/// "Each ..." with a one-turn freeze is no standing lock (ruling 10): only the standing "each X with Y" is.
#[test]
fn each_creature_frozen_once_is_not_stax() {
    check(&[("Spore Cloud", "", "stax"), ("Juvenile Mist Dragon", "", "stax")]);
}

/// Ruling 16: exile of only your own cards or spells (rebound included) is not `gy-hate`.
#[test]
fn near_misses_of_the_new_exile_wordings() {
    check(&[
        ("Purgatory", "", "gy-hate"),
        ("Grolnok, the Omnivore", "mill", "gy-hate"),
        ("Feather, the Redeemed", "", "gy-hate"),
        ("Ojer Pakpatiq, Deepest Epoch", "", "gy-hate"),
        // Rebound: "exile it as it resolves" must not cost the spell its own `removal`.
        ("Staggershock", "removal", "gy-hate"),
        ("Niv-Mizzet's Diary", "gy-hate", "removal"),
        ("River Song's Diary", "gy-hate", "removal"),
        ("Planar Void", "gy-hate", "removal"),
        ("Leyline of the Void", "gy-hate", "removal"),
    ]);
}

/// The whole-line reading of `death-exile` takes no `removal` from cards that also remove a permanent.
#[test]
fn real_removal_beside_an_exile_trigger_stays() {
    check(&[("Koh, the Face Stealer", "removal", ""), ("Patron of the Vein", "removal counters", "")]);
}

/// Ruling 22: over four roles the passive line goes last, but before printed lifelink; at exactly four nothing moves and
/// active life gain (The Darkness Crystal) is kept.
#[test]
fn ruling_22_order_at_and_over_the_cap() {
    for (name, roles) in [
        ("Garruk, Veiled Butcher", &["removal", "tokens", "draw", "discard"]),
        ("Kalitas, Traitor of Ghet", &["sac-outlet", "tokens", "counters", "gy-hate"]),
        ("Valentin, Dean of the Vein", &["tokens", "anthem", "counters", "gy-hate"]),
        ("The Darkness Crystal", &["ramp", "gy-hate", "counters", "lifegain"]),
    ] {
        assert_eq!(classify(name).roles, *roles, "{name}");
    }
}

/// FAILS (the parent too). Ruling 21: a freeze that happens once stays `removal` only, and a creature becomes monstrous
/// once. `restriction` reads "creatures don't untap during their controllers' untap steps" as a standing lock, and the
/// `removal` hit is refused (cause as in the next test).
#[test]
#[ignore = "KNOWN GAP (before rulings 21 and 22 too): Shipbreaker Kraken's one freeze is stax and not removal"]
fn fails_ruling_21_a_freeze_on_becoming_monstrous_happens_once() {
    check(&[("Shipbreaker Kraken", "removal", "stax")]);
}

/// FAILS (the parent too). Ruling 21: a lasting freeze is `removal`, and a repeatable one is `stax` "as well as `removal`".
/// The `removal` check refuses any sentence with "you control" that does not also name an opponent, so the duration "for
/// as long as you control this creature" costs both cards the role. Merchant Raiders gets only `stax`, Ty Lee nothing.
#[test]
#[ignore = "KNOWN GAP (before rulings 21 and 22 too): \"for as long as you control\" hides the removal"]
fn fails_ruling_21_the_duration_you_control_hides_removal() {
    check(&[("Merchant Raiders", "removal stax", ""), ("Ty Lee, Chi Blocker", "removal", "stax")]);
}

/// FAILS (the parent too). Ruling 21: a repeatable freeze for as long as Giant Oyster stays tapped, exactly as Rust Tick;
/// the duration stands before "doesn't untap", and `freeze-lock` reads it only after "untap step".
#[test]
#[ignore = "KNOWN GAP (before rulings 21 and 22 too): a duration written before the freeze is not read as stax"]
fn fails_ruling_21_giant_oyster_names_its_duration_first() {
    check(&[("Giant Oyster", "removal counters stax", "")]);
}

/// FAILS (the parent too). Rulings 10 and 21: Mindbender Spores repeats a freeze that lasts while its counters do (as Dread
/// Wight); Freyalise's Winds is a standing symmetric lock (as Temporal Distortion). Neither has any role.
#[test]
#[ignore = "KNOWN GAP (before rulings 21 and 22 too): two rare lock wordings are not read as stax"]
fn fails_rulings_10_and_21_rare_lock_wordings() {
    check(&[("Mindbender Spores", "stax", ""), ("Freyalise's Winds", "stax", "")]);
}

/// FAILS (the parent too). Ruling 21: "can't become untapped for as long as you control" is Dungeon Geists' freeze in other
/// words, once on entering: `removal` only. The card has no role.
#[test]
#[ignore = "KNOWN GAP (before rulings 21 and 22 too): \"can't become untapped\" is not read as removal"]
fn fails_ruling_21_cannot_become_untapped() {
    check(&[("Spider-Woman, Secret Agent", "removal", "stax")]);
}
