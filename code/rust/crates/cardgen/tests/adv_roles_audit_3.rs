//! Third adversarial review of the 2026-12-23 role rules (commit e54a6cf15). Every row is a real card with its real Oracle
//! text. The review confirmed no real card this commit made wrong, so all tests pass: they are the near misses that were
//! checked, and the primary-role ordering, which no other test reads. Roles come from the rules alone (no hand patches).

use cardgen::knowledge::{Card, Index};
use cardgen::roles::{Assignment, Classifier};
use std::sync::OnceLock;

const ORACLE: &str = r###"{"meta":{"schema":1,"bulk_updated_at":"2026-12-22T10:01:56+00:00"},"cards":[
{"name":"Combustion Technique","mana_cost":"{1}{R}","cmc":2.0,"type_line":"Instant — Lesson","oracle_text":"Combustion Technique deals damage equal to 2 plus the number of Lesson cards in your graveyard to target creature. If that creature would die this turn, exile it instead.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"522a04ff-cbfe-47b0-bd29-ef6fc27a6905"},
{"name":"Blitz of the Thunder-Raptor","mana_cost":"{1}{R}","cmc":2.0,"type_line":"Instant","oracle_text":"Blitz of the Thunder-Raptor deals damage to target creature or planeswalker equal to the number of instant and sorcery cards in your graveyard. If that creature or planeswalker would die this turn, exile it instead.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d2db3f9c-26fe-487b-bbb7-8bc6f33456f1"},
{"name":"Bouncer's Beatdown","mana_cost":"{2}{G}","cmc":3.0,"type_line":"Instant","oracle_text":"This spell costs {2} less to cast if it targets a black permanent.\nBouncer's Beatdown deals X damage to target creature or planeswalker, where X is the greatest power among creatures you control. If that creature or planeswalker would die this turn, exile it instead.","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"36ac8fc6-98ad-499b-9adf-046433e2c122"},
{"name":"Torch the Tower","mana_cost":"{R}","cmc":1.0,"type_line":"Instant","oracle_text":"Bargain (You may sacrifice an artifact, enchantment, or token as you cast this spell.)\nTorch the Tower deals 2 damage to target creature or planeswalker. If this spell was bargained, instead it deals 3 damage to that permanent and you scry 1.\nIf a permanent dealt damage by Torch the Tower would die this turn, exile it instead.","colors":["R"],"color_identity":["R"],"keywords":["Bargain","Scry"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"10d33e95-3e5d-447e-ba4a-acd3c33b4045"},
{"name":"Unnatural Aggression","mana_cost":"{2}{G}","cmc":3.0,"type_line":"Instant","oracle_text":"Devoid (This card has no color.)\nTarget creature you control fights target creature an opponent controls. If the creature an opponent controls would die this turn, exile it instead.","colors":[],"color_identity":["G"],"keywords":["Devoid","Fight"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"597d1dce-67e8-4c37-9781-eeaeb7c2d7b7"},
{"name":"Mawloc","mana_cost":"{X}{R}{G}","cmc":2.0,"type_line":"Creature — Tyranid","oracle_text":"Ravenous (This creature enters with X +1/+1 counters on it. If X is 5 or more, draw a card when it enters.)\nTerror from the Deep — When this creature enters, it fights up to one target creature an opponent controls. If that creature would die this turn, exile it instead.","power":"2","toughness":"2","colors":["G","R"],"color_identity":["G","R"],"keywords":["Ravenous","Fight","Terror from the Deep"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"e5d928dc-b465-4cf7-ab11-d5bd3328f8e7"},
{"name":"Faunsbane Troll","mana_cost":"{2}{B}{G}","cmc":4.0,"type_line":"Creature — Troll","oracle_text":"When this creature enters, create a Monster Role token attached to it. (Enchanted creature gets +1/+1 and has trample.)\n{1}, Sacrifice an Aura attached to this creature: This creature fights target creature you don't control. If that creature would die this turn, exile it instead. Activate only as a sorcery.","power":"4","toughness":"4","colors":["B","G"],"color_identity":["B","G"],"keywords":["Role token","Fight"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"b707c131-de13-4d4d-839d-b9f47d62f090"},
{"name":"Frostwielder","mana_cost":"{2}{R}{R}","cmc":4.0,"type_line":"Creature — Human Shaman","oracle_text":"If a creature dealt damage by this creature this turn would die, exile it instead.\n{T}: This creature deals 1 damage to any target.","power":"1","toughness":"2","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f895ec2e-7481-4280-a5c0-38b58c440faf"},
{"name":"Gnashing of Teeth","mana_cost":"{1}{B}{B}","cmc":3.0,"type_line":"Sorcery","oracle_text":"Choose one —\n• Target creature gets -5/-5 until end of turn. If that creature would die this turn, exile it instead.\n• Creatures target player controls get -1/-1 until end of turn.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"188a3f61-3f7c-450d-8ee7-e12ad13b86c6"},
{"name":"Chandra, Awakened Inferno","mana_cost":"{4}{R}{R}","cmc":6.0,"type_line":"Legendary Planeswalker — Chandra","oracle_text":"This spell can't be countered.\n+2: Each opponent gets an emblem with \"At the beginning of your upkeep, this emblem deals 1 damage to you.\"\n−3: Chandra deals 3 damage to each non-Elemental creature.\n−X: Chandra deals X damage to target creature or planeswalker. If a permanent dealt damage this way would die this turn, exile it instead.","loyalty":"6","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"7b2a600b-d6c8-45ff-a7fc-06105d27111f"},
{"name":"Grasping Giant","mana_cost":"{5}{W}","cmc":6.0,"type_line":"Creature — Giant","oracle_text":"Vigilance\nWhenever this creature becomes blocked by a creature, exile that creature until this creature leaves the battlefield.","power":"5","toughness":"7","colors":["W"],"color_identity":["W"],"keywords":["Vigilance"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d601a28d-a02f-45eb-9dab-a3cf50a87ca4"},
{"name":"Loyal Sentry","mana_cost":"{W}","cmc":1.0,"type_line":"Creature — Human Soldier","oracle_text":"When this creature blocks a creature, destroy that creature and this creature.","power":"1","toughness":"1","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"54b1a496-1f8e-4581-8260-bad57b25c6e3"},
{"name":"Cockatrice","mana_cost":"{3}{G}{G}","cmc":5.0,"type_line":"Creature — Cockatrice","oracle_text":"Flying\nWhenever this creature blocks or becomes blocked by a non-Wall creature, destroy that creature at end of combat.","power":"2","toughness":"4","colors":["G"],"color_identity":["G"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"af354337-424c-4c7e-8ca5-6149261368d2"},
{"name":"Hot Soup","mana_cost":"{1}","cmc":1.0,"type_line":"Artifact — Equipment","oracle_text":"Equipped creature can't be blocked.\nWhenever equipped creature is dealt damage, destroy it.\nEquip {3} ({3}: Attach to target creature you control. Equip only as a sorcery.)","colors":[],"color_identity":[],"keywords":["Equip"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a853e48b-1e15-4492-a5b4-9924b1a4cf9a"},
{"name":"Death Pits of Rath","mana_cost":"{3}{B}{B}","cmc":5.0,"type_line":"Enchantment","oracle_text":"Whenever a creature is dealt damage, destroy it. It can't be regenerated.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"aead53ef-ffcf-4ae2-ab81-40aa9627adc9"},
{"name":"Yawgmoth's Vile Offering","mana_cost":"{4}{B}","cmc":5.0,"type_line":"Legendary Sorcery","oracle_text":"(You may cast a legendary sorcery only if you control a legendary creature or planeswalker.)\nPut up to one target creature or planeswalker card from a graveyard onto the battlefield under your control. Destroy up to one target creature or planeswalker. Exile Yawgmoth's Vile Offering.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"740f9ab2-fc94-4abc-82b4-6b53116bf1a4"},
{"name":"Elspeth Conquers Death","mana_cost":"{3}{W}{W}","cmc":5.0,"type_line":"Enchantment — Saga","oracle_text":"(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI — Exile target permanent an opponent controls with mana value 3 or greater.\nII — Noncreature spells your opponents cast cost {2} more to cast until your next turn.\nIII — Return target creature or planeswalker card from your graveyard to the battlefield. Put a +1/+1 counter or a loyalty counter on it.","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"saga","legalities":{"commander":"legal"},"oracle_id":"40c88392-2aa7-4e12-86a4-8d680219e670"},
{"name":"Blood on the Snow","mana_cost":"{4}{B}{B}","cmc":6.0,"type_line":"Snow Sorcery","oracle_text":"Choose one —\n• Destroy all creatures.\n• Destroy all planeswalkers.\nThen return a creature or planeswalker card with mana value X or less from your graveyard to the battlefield, where X is the amount of {S} spent to cast this spell. ({S} is mana from a snow source.)","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"45f386ba-ad62-4c0e-b6ad-ae02ca8f2bec"},
{"name":"The Eldest Reborn","mana_cost":"{4}{B}","cmc":5.0,"type_line":"Enchantment — Saga","oracle_text":"(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI — Each opponent sacrifices a creature or planeswalker of their choice.\nII — Each opponent discards a card.\nIII — Put target creature or planeswalker card from a graveyard onto the battlefield under your control.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"saga","legalities":{"commander":"legal"},"oracle_id":"44ed4c0c-a012-4895-a547-b04150553bba"},
{"name":"Rescue Skiff","mana_cost":"{5}{W}","cmc":6.0,"type_line":"Artifact — Spacecraft","oracle_text":"When this Spacecraft enters, return target creature or enchantment card from your graveyard to the battlefield.\nStation (Tap another creature you control: Put charge counters equal to its power on this Spacecraft. Station only as a sorcery. It's an artifact creature at 10+.)\n10+ | Flying","power":"5","toughness":"6","colors":["W"],"color_identity":["W"],"keywords":["Station"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"112aaaf0-3301-4f79-9640-d36c75a0fb30"},
{"name":"Rewrite Regrets","mana_cost":"{3}{B}","cmc":4.0,"type_line":"Sorcery","oracle_text":"Return target creature or planeswalker card with mana value 6 or less from your graveyard to the battlefield.\nEmpower Jace 2. (Put two loyalty counters on a Jace token you control. If you don't control one, first create a blue Jace planeswalker token with \"[−1]: Surveil 1\" and \"[−3]: Draw a card.\")","colors":["B"],"color_identity":["B"],"keywords":["Surveil","Empower Jace"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"42565432-3a17-4274-87fc-016ab900e313"},
{"name":"Drudge Sentinel","mana_cost":"{2}{B}","cmc":3.0,"type_line":"Creature — Skeleton Warrior","oracle_text":"{3}: Tap this creature. It gains indestructible until end of turn. (Damage and effects that say \"destroy\" don't destroy it.)","power":"2","toughness":"1","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"71ecb454-3598-4860-bba1-b3932f906171"},
{"name":"Estwald Shieldbasher","mana_cost":"{3}{W}","cmc":4.0,"type_line":"Creature — Human Soldier","oracle_text":"Whenever this creature attacks, you may pay {1}. If you do, it gains indestructible until end of turn. (Damage and effects that say \"destroy\" don't destroy it.)","power":"4","toughness":"2","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a9f111aa-5d34-4317-9a03-35cd94a888c7"},
{"name":"Slimy Piper","mana_cost":"{1}{G}","cmc":2.0,"type_line":"Creature — Fungus Bard","oracle_text":"Whenever this creature attacks, it gets +1/+1 until end of turn. If you control four or more creatures, it gets +2/+2 and gains indestructible until end of turn instead. (Damage and effects that say \"destroy\" don't destroy it.)","power":"2","toughness":"1","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"be0c9947-3e7c-4b53-b87c-ff16ffd668ea"},
{"name":"Bristling Hydra","mana_cost":"{2}{G}{G}","cmc":4.0,"type_line":"Creature — Hydra","oracle_text":"When this creature enters, you get {E}{E}{E} (three energy counters).\nPay {E}{E}{E}: Put a +1/+1 counter on this creature. It gains hexproof until end of turn.","power":"4","toughness":"3","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"b3b23c58-0b7a-4fe4-a8e8-5320a7605724"},
{"name":"Wicked Wolf","mana_cost":"{2}{G}{G}","cmc":4.0,"type_line":"Creature — Wolf","oracle_text":"When this creature enters, it fights up to one target creature you don't control.\nSacrifice a Food: Put a +1/+1 counter on this creature. It gains indestructible until end of turn. Tap it.","power":"3","toughness":"3","colors":["G"],"color_identity":["G"],"keywords":["Fight"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"19cede61-1982-47d1-9e0e-49ac6de00798"},
{"name":"Trench Behemoth","mana_cost":"{5}{U}{U}","cmc":7.0,"type_line":"Creature — Kraken","oracle_text":"Return a land you control to its owner's hand: Untap this creature. It gains hexproof until end of turn.\nLandfall — Whenever a land you control enters, target creature an opponent controls attacks during its controller's next combat phase if able.","power":"7","toughness":"7","colors":["U"],"color_identity":["U"],"keywords":["Landfall"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"dc2b1863-b45c-4213-ad89-5e39432daca7"},
{"name":"Grievous Wound","mana_cost":"{3}{B}{B}","cmc":5.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant player\nEnchanted player can't gain life.\nWhenever enchanted player is dealt damage, they lose half their life, rounded up.","colors":["B"],"color_identity":["B"],"keywords":["Enchant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"4d97b9d1-1138-40da-b593-8065ea6ed7b3"},
{"name":"The One Ring","mana_cost":"{4}","cmc":4.0,"type_line":"Legendary Artifact","oracle_text":"Indestructible\nWhen The One Ring enters, if you cast it, you gain protection from everything until your next turn.\nAt the beginning of your upkeep, you lose 1 life for each burden counter on The One Ring.\n{T}: Put a burden counter on The One Ring, then draw a card for each burden counter on The One Ring.","colors":[],"color_identity":[],"keywords":["Indestructible"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"3aa83ed2-f48b-4ce6-a614-2c54ddf50538"},
{"name":"Snakeskin Veil","mana_cost":"{G}","cmc":1.0,"type_line":"Instant","oracle_text":"Put a +1/+1 counter on target creature you control. It gains hexproof until end of turn. (It can't be the target of spells or abilities your opponents control.)","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"1e6a24be-8281-41c1-a5ba-b68f0ef1d7b8"},
{"name":"Captain America, Steve Rogers","mana_cost":"{3}{W}{W}","cmc":5.0,"type_line":"Legendary Creature — Human Soldier Hero","oracle_text":"Lifelink (Damage dealt by this creature also causes you to gain that much life.)\nWhenever Captain America attacks, put a +1/+1 counter on another target creature you control. That creature gains indestructible until end of turn. (Damage and effects that say \"destroy\" don't destroy it.)","power":"4","toughness":"4","colors":["W"],"color_identity":["W"],"keywords":["Lifelink"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d2084a6b-3248-4ed4-8fb5-d9c439d1ee72"},
{"name":"Spectacular Tactics","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Instant","oracle_text":"Choose one —\n• Put a +1/+1 counter on target creature you control. It gains hexproof until end of turn.\n• Destroy target creature with power 4 or greater.","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"15948fdf-3f9e-4eed-b85b-c5a554ff0571"},
{"name":"Fae Flight","mana_cost":"{1}{U}","cmc":2.0,"type_line":"Enchantment — Aura","oracle_text":"Flash\nEnchant creature\nWhen this Aura enters, enchanted creature gains hexproof until end of turn.\nEnchanted creature gets +1/+0 and has flying.","colors":["U"],"color_identity":["U"],"keywords":["Enchant","Flash"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d3912c82-37f8-456e-ba49-65c7f5b39d13"},
{"name":"Archangel Avacyn // Avacyn, the Purifier","cmc":5.0,"type_line":"Legendary Creature — Angel // Legendary Creature — Angel","color_identity":["R","W"],"keywords":["Flying","Vigilance","Transform","Flash"],"layout":"transform","legalities":{"commander":"legal"},"oracle_id":"432b37a5-d32a-4b78-91ab-860aa026b7cc","card_faces":[{"name":"Archangel Avacyn","mana_cost":"{3}{W}{W}","type_line":"Legendary Creature — Angel","oracle_text":"Flash\nFlying, vigilance\nWhen Archangel Avacyn enters, creatures you control gain indestructible until end of turn.\nWhen a non-Angel creature you control dies, transform Archangel Avacyn at the beginning of the next upkeep.","power":"4","toughness":"4","colors":["W"]},{"name":"Avacyn, the Purifier","mana_cost":"","type_line":"Legendary Creature — Angel","oracle_text":"Flying\nWhen this creature transforms into Avacyn, the Purifier, it deals 3 damage to each other creature and each opponent.","power":"6","toughness":"5","colors":["R"]}]},
{"name":"Teyo, Lightshield Expert","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Legendary Creature — Human Cleric","oracle_text":"Flash\nWhen Teyo enters, target permanent you control gains hexproof until end of turn. Put a +1/+1 counter on it if it's a creature. Put a loyalty counter on it if it's a planeswalker. (It can't be the target of spells or abilities your opponents control.)","power":"1","toughness":"1","colors":["W"],"color_identity":["W"],"keywords":["Flash"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"77a9fac6-3c26-4456-9e0b-f5839a3dcae2"},
{"name":"Vigor","mana_cost":"{3}{G}{G}{G}","cmc":6.0,"type_line":"Creature — Elemental Incarnation","oracle_text":"Trample\nIf damage would be dealt to another creature you control, prevent that damage. Put a +1/+1 counter on that creature for each 1 damage prevented this way.\nWhen Vigor is put into a graveyard from anywhere, shuffle it into its owner's library.","power":"6","toughness":"6","colors":["G"],"color_identity":["G"],"keywords":["Trample"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"70787d8b-0a40-43ea-837a-9617dc13e7e5"},
{"name":"Unbreakable Formation","mana_cost":"{2}{W}","cmc":3.0,"type_line":"Instant","oracle_text":"Creatures you control gain indestructible until end of turn.\nAddendum — If you cast this spell during your main phase, put a +1/+1 counter on each of those creatures and they gain vigilance until end of turn.","colors":["W"],"color_identity":["W"],"keywords":["Addendum"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"97435e03-2fff-4fe0-8fa9-69ab0a046a33"}
]}"###;

fn load(tag: &str, text: &str) -> Index {
    let dir = std::env::temp_dir().join(format!("cardgen-adv-roles-audit-3-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("oracle.json"), text).unwrap();
    let index = Index::load(&dir.join("oracle.json")).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    index
}

fn card(name: &str) -> &'static Card {
    static INDEX: OnceLock<Index> = OnceLock::new();
    let index = INDEX.get_or_init(|| load("real", ORACLE));
    index.cards.iter().find(|c| c.raw.name == name).unwrap_or_else(|| panic!("no card {name}"))
}

fn classify(name: &str) -> Assignment {
    Classifier::new().unwrap().classify(card(name)).unwrap()
}

/// Each row: name, roles it must have, roles it must not have (space separated).
fn check(rows: &[(&str, &str, &str)]) {
    let mut wrong = Vec::new();
    for (name, has, not) in rows {
        let roles = classify(name).roles;
        for role in has.split_whitespace().filter(|r| !roles.iter().any(|x| x == r)) {
            wrong.push(format!("{name}: lacks {role} (roles {roles:?})"));
        }
        for role in not.split_whitespace().filter(|r| roles.iter().any(|x| x == r)) {
            wrong.push(format!("{name}: has {role} (roles {roles:?})"));
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// `removal`: a real removal effect beside the wordings `takes_only_your_own` and `EXILE_RIDER` now refuse.
#[test]
fn real_removal_beside_the_new_refusals_stays() {
    check(&[
        ("Combustion Technique", "removal", ""),
        ("Blitz of the Thunder-Raptor", "removal", ""),
        ("Bouncer's Beatdown", "removal", ""),
        ("Torch the Tower", "removal", ""),
        ("Unnatural Aggression", "removal", ""),
        ("Mawloc", "removal", ""),
        ("Faunsbane Troll", "removal", ""),
        ("Frostwielder", "removal", ""),
        ("Gnashing of Teeth", "removal wipe", ""),
        ("Chandra, Awakened Inferno", "removal wipe", ""),
        ("Grasping Giant", "removal", ""),
        ("Loyal Sentry", "removal", ""),
        ("Cockatrice", "removal", ""),
        ("Hot Soup", "removal", ""),
        ("Death Pits of Rath", "removal", ""),
        ("Yawgmoth's Vile Offering", "removal recursion reanimate", ""),
    ]);
}

/// C4: a card that can return a creature or another permanent is both roles; `creature_cards_only` must not take it.
#[test]
fn creature_or_other_permanent_cards_keep_both_graveyard_roles() {
    check(&[
        ("Elspeth Conquers Death", "removal recursion reanimate", ""),
        ("Blood on the Snow", "wipe recursion reanimate", ""),
        ("The Eldest Reborn", "recursion reanimate", ""),
        ("Rescue Skiff", "recursion reanimate", ""),
        ("Rewrite Regrets", "recursion reanimate", ""),
    ]);
}

/// Convention 1: a shield only for the card itself gives no role, whatever "it" follows in the line.
#[test]
fn a_shield_on_the_card_itself_is_not_protection() {
    check(&[
        ("Drudge Sentinel", "", "protection"),
        ("Estwald Shieldbasher", "", "protection"),
        ("Slimy Piper", "", "protection"),
        ("Bristling Hydra", "counters", "protection"),
        ("Wicked Wolf", "removal counters", "protection"),
        ("Trench Behemoth", "goad", "protection"),
    ]);
}

/// "Enchanted player can't gain life" restricts no play: a closer decoy for `aura-lock` than Pacifism.
#[test]
fn a_life_gain_lock_is_not_an_aura_lock() {
    check(&[("Grievous Wound", "", "stax")]);
}

/// Finding 12 of the second review: a one-turn shield that rides on a counter or on the permanent's own entry ranks after
/// the lasting effects; a team shield, a standing shield and a shield written first stay first.
#[test]
fn the_primary_role_is_the_lasting_effect() {
    let rows = [
        ("The One Ring", "draw"),
        ("Snakeskin Veil", "counters"),
        ("Captain America, Steve Rogers", "counters"),
        ("Spectacular Tactics", "counters"),
        ("Fae Flight", "evasion"),
        ("Archangel Avacyn // Avacyn, the Purifier", "protection"),
        ("Teyo, Lightshield Expert", "protection"),
        ("Vigor", "protection"),
        ("Unbreakable Formation", "protection"),
    ];
    let wrong: Vec<_> = rows
        .iter()
        .map(|(name, primary)| (name, primary, classify(name)))
        .filter(|(_, primary, a)| a.primary != **primary)
        .map(|(name, primary, a)| format!("{name}: primary is not {primary} (roles {:?})", a.roles))
        .collect();
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// Long lines built from the openings of this commit's patterns stay bounded.
#[test]
fn openings_of_the_new_patterns_stay_fast() {
    let openings = [
        "target creature. it, that creature gains ",
        "target green tapped creature. it gains, it gains. ",
        "put a +1/+1 counter on target creature. it gains hexproof ",
        "each opponent chooses a creature and then, ",
        "choose a creature that player controls. that player sacrifices ",
        "choose a creature card in graveyards. put a, return it and ",
        "chooses a land card with, in your graveyard. a. return ",
        "a card of your graveyard. put the other, ",
        "whenever a land, artifact is put into, whenever a permanent is ",
        "you and x each reveal the top card of your library. you each ",
        "each player reveals the top card of their library, then ",
        "if a creature dealt damage by x this turn would, ",
        "deals damage to, deals damage equal to target red ",
        "when this creature dies, \"if this creature would die, exile ",
        "top card of your library, search their library for a card, exile ",
        "whenever a creature you control, you sacrifice a, exile it ",
        "return target creature card with x from your graveyard to ",
        "1-9 | choose, return those cards to 10-20 | ",
    ];
    let cards: Vec<_> = openings
        .iter()
        .enumerate()
        .map(|(i, opening)| {
            serde_json::json!({"name": format!("Long {i}"), "type_line": "Enchantment", "cmc": 1.0, "layout": "normal",
                "oracle_text": opening.repeat(2000 / opening.len()), "color_identity": [], "keywords": [],
                "legalities": {"commander": "legal"}, "oracle_id": format!("00000000-0000-0000-0000-0000000000{i:02}")})
        })
        .collect();
    let meta = serde_json::json!({"schema": 1, "bulk_updated_at": "2026-12-22T10:01:56+00:00"});
    let long = load("long", &serde_json::json!({"meta": meta, "cards": cards}).to_string());
    assert_eq!(long.cards.len(), openings.len());
    let classifier = Classifier::new().unwrap();
    let mut slow = Vec::new();
    for card in &long.cards {
        let opening = card.raw.oracle_text.as_deref().unwrap().get(..40).unwrap();
        let start = std::time::Instant::now();
        classifier.classify(card).unwrap();
        let took = start.elapsed();
        println!("{:>8.1} ms  {opening}", took.as_secs_f64() * 1e3);
        if took.as_secs() >= 5 {
            slow.push(format!("{opening}: {took:?}"));
        }
    }
    assert!(slow.is_empty(), "{slow:?}");
}
