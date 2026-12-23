//! Real Oracle text frozen in a tracked fixture; no network and no generated catalog required.
use cardgen::data::Project;
use cardgen::knowledge::{self, FindError, Index, Query};
use cardgen::roles::{self, Assignment, Classifier, IDS, RULES, Taxonomy};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

const TAXONOMY: &str = include_str!("../../../../data/knowledge/roles.toml");
fn index() -> Index {
    Index::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/roles_oracle.json")).unwrap()
}
fn card<'a>(i: &'a Index, name: &str) -> &'a cardgen::knowledge::Card {
    let hits = i.lookup(name);
    assert_eq!(hits.len(), 1, "fixture lookup {name}");
    &i.cards[hits[0] as usize]
}
fn classify(i: &Index, name: &str) -> Assignment {
    Classifier::new().unwrap().classify(card(i, name)).unwrap()
}

// Real records (classifier fields only, 2026-12-11 bulk catalog) for rule ids whose real positive or decoy text the
// 364-card fixture above does not hold. One record per line; the fixture itself stays frozen.
const EXTRA_ORACLE: &str = r###"{"meta":{"schema":1,"bulk_updated_at":"2026-12-11T22:01:57.523+00:00"},"cards":[
{"name":"Demonic Consultation","mana_cost":"{B}","cmc":1.0,"type_line":"Instant","oracle_text":"Choose a card name. Exile the top six cards of your library, then reveal cards from the top of your library until you reveal a card with the chosen name. Put that card into your hand and exile all other cards revealed this way.","color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"9a1412db-45ad-46ea-8f12-a85d203113d8"},
{"name":"Abundant Harvest","mana_cost":"{G}","cmc":1.0,"type_line":"Sorcery","oracle_text":"Choose land or nonland. Reveal cards from the top of your library until you reveal a card of the chosen kind. Put that card into your hand and the rest on the bottom of your library in a random order.","color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"34841228-31ac-48ac-b6d6-486b5e1e07dd"},
{"name":"Blizzard Brawl","mana_cost":"{G}","cmc":1.0,"type_line":"Snow Sorcery","oracle_text":"Choose target creature you control and target creature you don't control. If you control three or more snow permanents, the creature you control gets +1/+0 and gains indestructible until end of turn. Then those creatures fight each other. (Each deals damage equal to its power to the other.)","color_identity":["G"],"keywords":["Fight"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"25a0fe3b-59c8-496a-a8d6-fca966ca6602"},
{"name":"Golden Guardian // Gold-Forge Garrison","cmc":4.0,"type_line":"Artifact Creature — Golem // Land","color_identity":[],"keywords":["Transform","Fight","Defender"],"produced_mana":["B","G","R","U","W"],"layout":"transform","legalities":{"commander":"legal"},"card_faces":[{"name":"Golden Guardian","mana_cost":"{4}","type_line":"Artifact Creature — Golem","oracle_text":"Defender\n{2}: This creature fights another target creature you control. When this creature dies this turn, return it to the battlefield transformed under your control.","power":"4","toughness":"4","colors":[]},{"name":"Gold-Forge Garrison","mana_cost":"","type_line":"Land","oracle_text":"(Transforms from Golden Guardian.)\n{T}: Add two mana of any one color.\n{4}, {T}: Create a 4/4 colorless Golem artifact creature token.","colors":[]}],"oracle_id":"58afb897-4d57-4b53-a5c3-b532cb3d5180"},
{"name":"Deglamer","mana_cost":"{1}{G}","cmc":2.0,"type_line":"Instant","oracle_text":"Choose target artifact or enchantment. Its owner shuffles it into their library.","color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"049d2e18-8fa9-44d9-8618-f675592cb624"},
{"name":"Memory Lapse","mana_cost":"{1}{U}","cmc":2.0,"type_line":"Instant","oracle_text":"Counter target spell. If that spell is countered this way, put it on top of its owner's library instead of into that player's graveyard.","color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"bbfb3e4a-b389-4391-8141-13b68c0ef2e0"},
{"name":"Aetherspouts","mana_cost":"{3}{U}{U}","cmc":5.0,"type_line":"Instant","oracle_text":"For each attacking creature, its owner puts it on their choice of the top or bottom of their library.","color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"48369aec-a991-4bef-8554-01c84302b063"},
{"name":"Endless Detour","mana_cost":"{G}{W}{U}","cmc":3.0,"type_line":"Instant","oracle_text":"The owner of target spell, nonland permanent, or card in a graveyard puts it on their choice of the top or bottom of their library.","color_identity":["G","U","W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d65728cf-e9ce-46d8-a890-e1295b18cfbe"},
{"name":"Weakness","mana_cost":"{B}","cmc":1.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets -2/-1.","color_identity":["B"],"keywords":["Enchant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f07a24c0-bf3c-4733-9473-c6be3b16950e"},
{"name":"Riot Spikes","mana_cost":"{B/R}","cmc":1.0,"type_line":"Enchantment — Aura","oracle_text":"({B/R} can be paid with either {B} or {R}.)\nEnchant creature\nEnchanted creature gets +2/-1.","color_identity":["B","R"],"keywords":["Enchant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"3df676fe-c4f8-41c0-9743-781090bdc547"},
{"name":"Procrastinate","mana_cost":"{X}{U}","cmc":1.0,"type_line":"Sorcery","oracle_text":"Tap target creature. Put twice X stun counters on it. (If a permanent with a stun counter would become untapped, remove one from it instead.)","color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"6f8fa68e-e961-4ae1-b27d-22d87e90f26b"},
{"name":"Sleep-Cursed Faerie","mana_cost":"{U}","cmc":1.0,"type_line":"Creature — Faerie Wizard","oracle_text":"Flying, ward {2}\nThis creature enters tapped with three stun counters on it. (If it would become untapped, remove a stun counter from it instead.)\n{1}{U}: Untap this creature.","color_identity":["U"],"keywords":["Flying","Ward"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a17633aa-b1a7-4ae5-b051-6747975d8a2f","power":"3","toughness":"3"}
,
{"name":"Explore","mana_cost":"{1}{G}","cmc":2.0,"type_line":"Sorcery","oracle_text":"You may play an additional land this turn.\nDraw a card.","color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"b8f566ea-8283-4afa-9ac8-737e26419283"},
{"name":"Crucible of Worlds","mana_cost":"{3}","cmc":3.0,"type_line":"Artifact","oracle_text":"You may play lands from your graveyard.","color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"33c722cf-b4bf-431f-aefd-ee96241a7fbf"},
{"name":"Mana Reflection","mana_cost":"{4}{G}{G}","cmc":6.0,"type_line":"Enchantment","oracle_text":"If you tap a permanent for mana, it produces twice as much of that mana instead.","color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a3a8a044-283d-443e-bc40-c2f826d70c22"},
{"name":"Damping Sphere","mana_cost":"{2}","cmc":2.0,"type_line":"Artifact","oracle_text":"If a land is tapped for two or more mana, it produces {C} instead of any other type and amount.\nEach spell a player casts costs {1} more to cast for each other spell that player has cast this turn.","color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"fd50d76c-7654-47b9-a5b6-d075874e4357"},
{"name":"Gaea's Cradle","mana_cost":"","cmc":0.0,"type_line":"Legendary Land","oracle_text":"{T}: Add {G} for each creature you control.","color_identity":["G"],"keywords":[],"produced_mana":["G"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"7c427c3d-ecd8-45ef-bebd-8f10f4a311db"},
{"name":"Arbor Elf","mana_cost":"{G}","cmc":1.0,"type_line":"Creature — Elf Druid","oracle_text":"{T}: Untap target Forest.","color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"4567a528-75f0-4ea6-b927-3a500caf76ac","power":"1","toughness":"1"},
{"name":"Dawn's Reflection","mana_cost":"{3}{G}","cmc":4.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant land\nWhenever enchanted land is tapped for mana, its controller adds an additional two mana in any combination of colors.","color_identity":["G"],"keywords":["Enchant"],"produced_mana":["B","G","R","U","W"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"362b7838-3b70-4a00-8c26-1c8b8a3b6acf"},
{"name":"Mana Flare","mana_cost":"{2}{R}","cmc":3.0,"type_line":"Enchantment","oracle_text":"Whenever a player taps a land for mana, that player adds one mana of any type that land produced.","color_identity":["R"],"keywords":[],"produced_mana":["B","G","R","U","W"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"97159138-c34b-416e-b079-5c952383a243"},
{"name":"Barkchannel Pathway // Tidechannel Pathway","cmc":0.0,"type_line":"Land // Land","color_identity":["G","U"],"keywords":[],"produced_mana":["G","U"],"layout":"modal_dfc","legalities":{"commander":"legal"},"card_faces":[{"name":"Barkchannel Pathway","mana_cost":"","type_line":"Land","oracle_text":"{T}: Add {G}.","colors":[]},{"name":"Tidechannel Pathway","mana_cost":"","type_line":"Land","oracle_text":"{T}: Add {U}.","colors":[]}],"oracle_id":"59d22de5-e310-44d7-89cf-ef3529e40cef"},
{"name":"Coral Atoll","mana_cost":"","cmc":0.0,"type_line":"Land","oracle_text":"This land enters tapped.\nWhen this land enters, sacrifice it unless you return an untapped Island you control to its owner's hand.\n{T}: Add {C}{U}.","color_identity":["U"],"keywords":[],"produced_mana":["C","U"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"3f347ebf-e0d2-4ae0-ad84-df7a460404e0"},
{"name":"Shimmerdrift Vale","mana_cost":"","cmc":0.0,"type_line":"Snow Land","oracle_text":"This land enters tapped.\nAs this land enters, choose a color.\n{T}: Add one mana of the chosen color.","color_identity":[],"keywords":[],"produced_mana":["B","G","R","U","W"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"2ac34f3e-822d-4fde-99ca-a31c4d9503fd"},
{"name":"Utopia Sprawl","mana_cost":"{G}","cmc":1.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant Forest\nAs this Aura enters, choose a color.\nWhenever enchanted Forest is tapped for mana, its controller adds an additional one mana of the chosen color.","color_identity":["G"],"keywords":["Enchant"],"produced_mana":["B","G","R","U","W"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"00d8efa6-a2d9-4249-8da7-b45173675329"},
{"name":"Simic Growth Chamber","mana_cost":"","cmc":0.0,"type_line":"Land","oracle_text":"This land enters tapped.\nWhen this land enters, return a land you control to its owner's hand.\n{T}: Add {G}{U}.","color_identity":["G","U"],"keywords":[],"produced_mana":["G","U"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"046f5783-cc7b-416a-8cf6-2bcef9c2cc1a"},
{"name":"Doubling Season","mana_cost":"{4}{G}","cmc":5.0,"type_line":"Enchantment","oracle_text":"If an effect would create one or more tokens under your control, it creates twice that many of those tokens instead.\nIf an effect would put one or more counters on a permanent you control, it puts twice that many of those counters on that permanent instead.","color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"01546b7d-a233-4176-8843-d732074dc5b6"},
{"name":"Peregrin Took","mana_cost":"{2}{G}","cmc":3.0,"type_line":"Legendary Creature — Halfling Citizen","oracle_text":"If one or more tokens would be created under your control, those tokens plus an additional Food token are created instead. (It's an artifact with \"{2}, {T}, Sacrifice this token: You gain 3 life.\")\nSacrifice three Foods: Draw a card.","color_identity":["G"],"keywords":["Food"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"188da0ad-8524-4fb2-915e-1876dc9df89f","power":"2","toughness":"3"},
{"name":"Loading Zone","mana_cost":"{3}{G}","cmc":4.0,"type_line":"Enchantment","oracle_text":"If one or more counters would be put on a creature, Spacecraft, or Planet you control, twice that many of each of those kinds of counters are put on it instead.\nWarp {G} (You may cast this card from your hand for its warp cost. Exile this enchantment at the beginning of the next end step, then you may cast it from exile on a later turn.)","color_identity":["G"],"keywords":["Warp"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"16156274-8dc0-439c-94c4-e8c89bbb5687"},
{"name":"Halving Season","mana_cost":"{4}{B}","cmc":5.0,"type_line":"Enchantment","oracle_text":"If an opponent would create one or more tokens, they create half that many of each of those kinds of tokens instead, rounded down.\nIf an opponent would put one or more counters on a permanent or player, they put half that many of each of those kinds of counters on that permanent or player instead, rounded down.","color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"not_legal"},"oracle_id":"4d4ad5b2-b22d-497f-bd9a-282bf5c33947"}
,
{"name":"All Is Dust","mana_cost":"{7}","cmc":7.0,"type_line":"Kindred Sorcery — Eldrazi","oracle_text":"Each player sacrifices all permanents they control that are one or more colors.","color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"14693689-d087-43b6-9c3f-63ab0648fc20"},
{"name":"Diabolic Edict","mana_cost":"{1}{B}","cmc":2.0,"type_line":"Instant","oracle_text":"Target player sacrifices a creature of their choice.","color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"058917c1-21ab-488a-9f9c-591c55f3c596"},
{"name":"Ravenous Tyrannosaurus","mana_cost":"{4}{R}{G}","cmc":6.0,"type_line":"Creature — Dinosaur","oracle_text":"Devour 3 (As this creature enters, you may sacrifice any number of creatures. It enters with three times that many +1/+1 counters on it.)\nWhenever this creature attacks, it deals damage equal to its power to up to one other target creature. Excess damage is dealt to that creature's controller instead.","color_identity":["G","R"],"keywords":["Devour"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"9cfac390-4638-4654-8b50-65c0f0886b18","power":"6","toughness":"6"},
{"name":"Gravitic Punch","mana_cost":"{3}{R}","cmc":4.0,"type_line":"Sorcery","oracle_text":"Target creature you control deals damage equal to its power to target player.\nJump-start (You may cast this card from your graveyard by discarding a card in addition to paying its other costs. Then exile this card.)","color_identity":["R"],"keywords":["Jump","Jump-start"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"90ea4c57-e0ff-4697-912c-c6e2dc873529"},
{"name":"Crackle with Power","mana_cost":"{X}{X}{X}{R}{R}","cmc":2.0,"type_line":"Sorcery","oracle_text":"Crackle with Power deals five times X damage to each of up to X targets.","color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"273f5483-b67e-4dd6-bba8-c0a047fa34d7"},
{"name":"Ashmouth Hound","mana_cost":"{1}{R}","cmc":2.0,"type_line":"Creature — Elemental Dog","oracle_text":"Whenever this creature blocks or becomes blocked by a creature, this creature deals 1 damage to that creature.","color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d40fd63b-f55d-49f6-b4e5-a8d00f22e8e1","power":"2","toughness":"1"},
{"name":"Descent of the Dragons","mana_cost":"{4}{R}{R}","cmc":6.0,"type_line":"Sorcery","oracle_text":"Destroy any number of target creatures. For each creature destroyed this way, its controller creates a 4/4 red Dragon creature token with flying.","color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d32c6f64-c4b0-4451-8986-a0abc1fc2bb3"},
{"name":"Morningtide's Light","mana_cost":"{3}{W}","cmc":4.0,"type_line":"Sorcery","oracle_text":"Exile any number of target creatures. At the beginning of the next end step, return those cards to the battlefield tapped under their owners' control.\nUntil your next turn, prevent all damage that would be dealt to you.\nExile Morningtide's Light.","color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a25bcf65-4417-45e9-a4b1-94e0ea78af63"},
{"name":"Skinrender","mana_cost":"{2}{B}{B}","cmc":4.0,"type_line":"Creature — Phyrexian Zombie","oracle_text":"When this creature enters, put three -1/-1 counters on target creature.","color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"c5c225a6-6a5e-4905-9412-dad15ba645b4","power":"3","toughness":"3"},
{"name":"Plague Belcher","mana_cost":"{2}{B}","cmc":3.0,"type_line":"Creature — Zombie Beast","oracle_text":"Menace\nWhen this creature enters, put two -1/-1 counters on target creature you control.\nWhenever another Zombie you control dies, each opponent loses 1 life.","color_identity":["B"],"keywords":["Menace"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f086a82d-8dbe-4d02-a076-03789704e9d4","power":"5","toughness":"4"},
{"name":"Jeska's Will","mana_cost":"{2}{R}","cmc":3.0,"type_line":"Sorcery","oracle_text":"Choose one. If you control a commander as you cast this spell, you may choose both instead.\n• Add {R} for each card in target opponent's hand.\n• Exile the top three cards of your library. You may play them this turn.","color_identity":["R"],"keywords":[],"produced_mana":["R"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"0fd114c4-092b-4e28-b0dc-ef529f3bc73e"},
{"name":"Abbot of Keral Keep","mana_cost":"{1}{R}","cmc":2.0,"type_line":"Creature — Human Monk","oracle_text":"Prowess (Whenever you cast a noncreature spell, this creature gets +1/+1 until end of turn.)\nWhen this creature enters, exile the top card of your library. Until end of turn, you may play that card.","color_identity":["R"],"keywords":["Prowess"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"09be0f69-9c7f-491f-964d-bfbbc2d4251f","power":"2","toughness":"1"},
{"name":"Cabal Therapy","mana_cost":"{B}","cmc":1.0,"type_line":"Sorcery","oracle_text":"Choose a nonland card name. Target player reveals their hand and discards all cards with that name.\nFlashback—Sacrifice a creature. (You may cast this card from your graveyard for its flashback cost. Then exile it.)","color_identity":["B"],"keywords":["Flashback"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"018107d1-ebf7-4657-bc91-c8374af55cc5"},
{"name":"Telepathy","mana_cost":"{U}","cmc":1.0,"type_line":"Enchantment","oracle_text":"Your opponents play with their hands revealed.","color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d2e647ac-717f-46e6-baa8-6a793e7bdc32"},
{"name":"Skullcap Snail","mana_cost":"{1}{B}","cmc":2.0,"type_line":"Creature — Fungus Snail","oracle_text":"When this creature enters, target opponent exiles a card from their hand.","color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"6420e8a0-3ef4-4f95-bb6a-12409eef4d48","power":"1","toughness":"1"},
{"name":"Ensnaring Bridge","mana_cost":"{3}","cmc":3.0,"type_line":"Artifact","oracle_text":"Creatures with power greater than the number of cards in your hand can't attack.","color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"dade5835-ccaf-45e3-b9a3-46017e0384b3"},
{"name":"Leyline of the Void","mana_cost":"{2}{B}{B}","cmc":4.0,"type_line":"Enchantment","oracle_text":"If this card is in your opening hand, you may begin the game with it on the battlefield.\nIf a card would be put into an opponent's graveyard from anywhere, exile it instead.","color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f4e32fc1-1b8d-441e-8e76-71f19f98e925"},
{"name":"Treasure Cruise","mana_cost":"{7}{U}","cmc":8.0,"type_line":"Sorcery","oracle_text":"Delve (Each card you exile from your graveyard while casting this spell pays for {1}.)\nDraw three cards.","color_identity":["U"],"keywords":["Delve"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"5b6bdf5a-2742-4851-92cd-a857a3852836"},
{"name":"Zombie Master","mana_cost":"{1}{B}{B}","cmc":3.0,"type_line":"Creature — Zombie","oracle_text":"Other Zombie creatures have swampwalk. (They can't be blocked as long as defending player controls a Swamp.)\nOther Zombies have \"{B}: Regenerate this permanent.\"","color_identity":["B"],"keywords":["Regenerate"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"5446c92f-ff22-4e9b-a2f6-e64c8560c1e0","power":"2","toughness":"3"},
{"name":"Bog Wraith","mana_cost":"{3}{B}","cmc":4.0,"type_line":"Creature — Wraith","oracle_text":"Swampwalk (This creature can't be blocked as long as defending player controls a Swamp.)","color_identity":["B"],"keywords":["Landwalk","Swampwalk"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"508248d1-09a4-4e41-a4c9-286618e5061e","power":"3","toughness":"3"},
{"name":"Duelist's Heritage","mana_cost":"{2}{W}","cmc":3.0,"type_line":"Enchantment","oracle_text":"Whenever one or more creatures attack, you may have target attacking creature gain double strike until end of turn.","color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"5cdc4654-b8c5-4599-a1d2-9e9d5f6509cb"},
{"name":"Boros Swiftblade","mana_cost":"{R}{W}","cmc":2.0,"type_line":"Creature — Human Soldier","oracle_text":"Double strike","color_identity":["R","W"],"keywords":["Double strike"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"377e4dad-866b-4e02-8c10-072bf7f000be","power":"1","toughness":"2"},
{"name":"Buried Alive","mana_cost":"{2}{B}","cmc":3.0,"type_line":"Sorcery","oracle_text":"Search your library for up to three creature cards, put them into your graveyard, then shuffle.","color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8203c621-a1a0-4865-8c9a-0d4064c86107"}
]}"###;
fn extra_index() -> Index {
    let dir = std::env::temp_dir().join(format!("roles-extra-oracle-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("oracle.json");
    std::fs::write(&path, EXTRA_ORACLE).unwrap();
    let index = Index::load(&path).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    index
}

#[test]
fn every_rule_has_real_positive_and_decoy_oracle_text() {
    // One independently chosen positive and negative per rule id, including reminder and incidental-effect bait.
    let cases = [
        ("alternate-win", "Revel in Riches", "Demonic Tutor"),
        ("mana", "Ashnod's Altar", "The Pride of Hull Clade"),
        ("land-ramp", "Natural Connection", "Evolving Wilds"),
        ("fixing", "Windswept Heath", "Loyal Warhound"),
        ("library-search", "Demonic Tutor", "Furnace Host Charger"),
        ("counter-spell", "Counterspell", "Tomakul Honor Guard"),
        ("mass-removal", "Toxic Deluge", "Lightning Bolt"),
        ("single-removal", "Skywhaler's Shot", "Metallic Mastery"),
        ("exile-return", "Ephemerate", "Reanimate"),
        ("protect", "Heroic Intervention", "Invisible Stalker"),
        ("card-advantage", "Consecrated Sphinx", "Smash"),
        ("filter", "Ponder", "Skywhaler's Shot"),
        ("opponent-discard", "Mind Twist", "Deepcavern Imp"),
        ("graveyard-hate", "Relic of Progenitus", "Eternal Witness"),
        ("graveyard-reuse", "Eternal Witness", "Reanimate"),
        ("graveyard-battlefield", "Agadeem's Awakening // Agadeem, the Undercrypt", "Ephemerate"),
        ("mill", "Deadbridge Chant", "Deadly Dispute"),
        ("fill-graveyard", "Buried Alive", "Deadbridge Chant"),
        ("copy", "Twinflame", "Emeritus of Conflict // Lightning Bolt"),
        ("create-token", "Undercity Dire Rat", "Ugin's Mastery"),
        ("team-pump", "Obelisk of Urd", "Heroic Intervention"),
        ("sacrifice-cost", "Carrion Feeder", "Mogg Fanatic"),
        ("life-loss", "Exsanguinate", "Lightning Bolt"),
        ("gain-life", "Polluted Bonds", "Sephiroth's Intervention"),
        ("counters", "Arbor Armament", "Spark Double"),
        ("extra-phase", "Time Warp", "Ogre Berserker"),
        ("grant-evasion", "Silverblade Paladin", "Invisible Stalker"),
        ("restriction", "Propaganda", "Mask of Intolerance"),
        ("name-tutor", "Demonic Consultation", "Abundant Harvest"),
        ("fight", "Blizzard Brawl", "Golden Guardian // Gold-Forge Garrison"),
        ("tuck", "Deglamer", "Memory Lapse"),
        ("tuck-spell", "Endless Detour", "Deglamer"),
        ("tuck-all", "Aetherspouts", "Endless Detour"),
        ("aura-shrink", "Weakness", "Riot Spikes"),
        ("stun-lock", "Procrastinate", "Sleep-Cursed Faerie"),
        ("extra-land", "Explore", "Crucible of Worlds"),
        ("mana-double", "Mana Reflection", "Damping Sphere"),
        ("x-land", "Gaea's Cradle", "Arbor Elf"),
        ("mana-double-fixing", "Dawn's Reflection", "Mana Flare"),
        ("dual-land", "Barkchannel Pathway // Tidechannel Pathway", "Coral Atoll"),
        ("chosen-colour-land", "Shimmerdrift Vale", "Utopia Sprawl"),
        ("bounce-land", "Simic Growth Chamber", "Coral Atoll"),
        ("token-double", "Doubling Season", "Peregrin Took"),
        ("counter-double", "Loading Zone", "Halving Season"),
        ("mass-sacrifice", "All Is Dust", "Diabolic Edict"),
        ("bite", "Ravenous Tyrannosaurus", "Gravitic Punch"),
        ("targeted-damage", "Crackle with Power", "Ashmouth Hound"),
        ("multi-target", "Descent of the Dragons", "Morningtide's Light"),
        ("minus-counters", "Skinrender", "Plague Belcher"),
        ("impulse", "Jeska's Will", "Abbot of Keral Keep"),
        ("reveal-discard", "Cabal Therapy", "Telepathy"),
        ("hand-exile", "Skullcap Snail", "Ensnaring Bridge"),
        ("graveyard-exile", "Leyline of the Void", "Treasure Cruise"),
        ("landwalk-grant", "Zombie Master", "Bog Wraith"),
        ("double-strike-grant", "Duelist's Heritage", "Boros Swiftblade"),
    ];
    let i = index();
    let extra = extra_index();
    // The fixture first, then the extra records.
    let real = |name: &str| {
        let (index, hits) = [&i, &extra]
            .into_iter()
            .map(|x| (x, x.lookup(name)))
            .find(|(_, h)| !h.is_empty())
            .unwrap_or_else(|| panic!("no real record for {name}"));
        assert_eq!(hits.len(), 1, "lookup {name}");
        &index.cards[hits[0] as usize]
    };
    let classifier = Classifier::new().unwrap();
    assert_eq!(cases.len(), RULES.len());
    for rule in RULES {
        let (_, positive, negative) = cases.iter().find(|(id, _, _)| *id == rule.id).unwrap();
        let yes = classifier.classify(real(positive)).unwrap();
        let no = classifier.classify(real(negative)).unwrap();
        assert_eq!(
            yes.evidence.get(rule.role).map(|e| e.rule.as_str()),
            Some(rule.id),
            "{} {positive}: {yes:?}",
            rule.id
        );
        assert!(!no.roles.iter().any(|r| r == rule.role), "{} bait {negative}: {no:?}", rule.id);
    }
}

#[test]
fn face_indices_keyword_and_cost_conventions() {
    let i = index();
    for (name, expected) in [
        ("Deadly Dispute", vec!["draw", "tokens"]),
        ("Lion's Eye Diamond", vec!["ramp", "fixing"]),
        ("Maze Skullbomb", vec![]),
        ("K'rrik, Son of Yawgmoth", vec!["ramp", "counters", "lifegain"]),
        ("Evolving Wilds", vec!["fixing"]),
        ("The Pride of Hull Clade", vec!["draw"]),
        ("Spark Double", vec!["copy"]),
        ("Arbor Armament", vec!["counters"]),
    ] {
        assert_eq!(classify(&i, name).roles, expected, "{name}");
    }
    let mdfc = classify(&i, "Agadeem's Awakening // Agadeem, the Undercrypt");
    assert_eq!(mdfc.roles, ["reanimate"]);
    assert_eq!(mdfc.evidence["reanimate"].face, Some(0));
    let prepare = classify(&i, "Emeritus of Conflict // Lightning Bolt");
    assert_eq!(prepare.roles, ["removal"]);
    assert_eq!(prepare.evidence["removal"].face, Some(1));
    let pw = classify(&i, "Elspeth, Sun's Champion");
    assert!(!pw.roles.contains(&"anthem".into()), "ultimate cannot supply a role");
}

#[test]
fn reminder_and_self_name_substitution_is_case_sensitive_and_whole_word() {
    let i = index();
    let c = card(&i, "Scion of the Ur-Dragon");
    assert_eq!(
        roles::normalize(c, "Scion of the Ur-Dragon (counter it unless (pay)) becomes a copy."),
        "~  becomes a copy."
    );
    let c = card(&i, "K'rrik, Son of Yawgmoth");
    assert_eq!(
        roles::normalize(c, "K'rrik, Son of Yawgmoth K'rrik K'rrik's K'rrikish k'rrik"),
        "~ ~ ~'s K'rrikish k'rrik"
    );
}

#[test]
fn taxonomy_guards_cover_every_rule_evidence_and_role_ids_are_exact() {
    let t = Taxonomy::parse(TAXONOMY).unwrap();
    assert_eq!(t.role.len(), IDS.len());
    let i = index();
    let classifier = Classifier::new().unwrap();
    for c in &i.cards {
        let a = classifier.classify(c).unwrap();
        assert!(a.roles.len() <= 4);
        assert_eq!(a.primary, a.roles.first().cloned().unwrap_or_default());
        for r in &a.roles {
            let e = &a.evidence[r];
            let lines = c.lines();
            let (face, line) = lines[e.line.unwrap()];
            assert_eq!(face, e.face);
            let guard = &t.role.iter().find(|d| &d.id == r).unwrap().guard;
            assert!(fancy_regex::Regex::new(guard).unwrap().is_match(line).unwrap(), "{} {r} {line}", c.raw.name);
        }
    }
    assert!(Taxonomy::parse(&TAXONOMY.replace("version = 1", "version = 2")).is_err());
}

#[test]
fn routing_is_explicit_and_does_not_hide_unknown_lines() {
    let i = index();
    assert!(!classify(&i, "Counterspell").needs_llm);
    assert!(!classify(&i, "Ogre Berserker").needs_llm);
    assert!(classify(&i, "Skywhaler's Shot").needs_llm, "only R+L role matched");
    assert!(classify(&i, "Ugin's Mastery").needs_llm, "unparsed manifest effect");
}

#[test]
fn override_wins_even_over_certain_and_invalid_overrides_are_errors() {
    let i = index();
    let map = roles::generate(&i, "[[card]]\nname='Counterspell'\nroles=['draw']\nnote='test override'\n").unwrap();
    let a = &map[&card(&i, "Counterspell").raw.oracle_id];
    assert_eq!(a.roles, ["draw"]);
    assert_eq!(a.evidence["draw"].source, roles::Source::Override);
    assert!(!a.needs_llm);
    for text in [
        "[[card]]\nname='Counterspell'\nroles=['bad']\nnote='test'",
        "[[card]]\nname='Counterspell'\nroles=['draw','draw']\nnote='test'",
        "[[card]]\nname='Counterspell'\nroles=[]\nnote=''",
        "[[card]]\nname='missing'\nroles=[]\nnote='test'",
    ] {
        assert!(roles::generate(&i, text).is_err(), "{text}");
    }
    let cleared = roles::generate(&i, "[[card]]\nname='Counterspell'\nroles=[]\nnote='test'\n").unwrap();
    assert!(cleared[&card(&i, "Counterspell").raw.oracle_id].roles.is_empty());
}

struct Env(PathBuf);
impl Env {
    fn new() -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "roles-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let dir = root.join("data/knowledge");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/roles_oracle.json"),
            dir.join("oracle.json"),
        )
        .unwrap();
        std::fs::write(dir.join("roles.toml"), TAXONOMY).unwrap();
        std::fs::write(dir.join("roles_overrides.toml"), "").unwrap();
        std::fs::write(
            root.join("data/decks.json"),
            r#"{"mine":[{"key":"test","commander":"Counterspell","cards":["Counterspell"]}]}"#,
        )
        .unwrap();
        std::fs::write(
            root.join("data/cards.json"),
            r#"{"cards":[{"name":"Counterspell","source":"manual","tags":{"ctr":"any"}}]}"#,
        )
        .unwrap();
        Self(root)
    }
    fn project(&self) -> Project {
        Project::new(&self.0)
    }
    fn args(&self, args: &[&str]) -> Vec<String> {
        args.iter()
            .map(|s| s.to_string())
            .chain(["--data-dir".into(), self.0.join("data/knowledge").display().to_string()])
            .collect()
    }
    fn command(&self, args: &[&str]) -> Result<(String, bool), String> {
        roles::command(&self.project(), &self.args(args))
    }
    fn find(&self, args: &[&str]) -> Result<String, FindError> {
        knowledge::find(&self.project(), &self.args(args))
    }
}
impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn deterministic_generation_find_side_table_and_additive_json() {
    let e = Env::new();
    let before: Value = serde_json::from_str(&e.find(&["--name", "Counterspell", "--json"]).unwrap()).unwrap();
    assert!(before[0].get("roles").is_none());
    assert!(e.find(&["--role", "draw"]).unwrap_err().to_string().contains("cardgen roles --rules"));
    e.command(&["--rules"]).unwrap();
    let path = e.0.join("data/knowledge/roles.json");
    let first = std::fs::read(&path).unwrap();
    e.command(&["--rules"]).unwrap();
    assert_eq!(first, std::fs::read(&path).unwrap());
    let after: Value = serde_json::from_str(&e.find(&["--name", "Counterspell", "--json"]).unwrap()).unwrap();
    assert_eq!(after[0]["roles"], json!(["counter"]));
    assert_eq!(after[0]["primary"], "counter");
    for (key, value) in before[0].as_object().unwrap() {
        assert_eq!(after[0].get(key), Some(value));
    }
    let both: Value =
        serde_json::from_str(&e.find(&["--role", "ramp", "--role", "sac-outlet", "--json"]).unwrap()).unwrap();
    assert!(both.as_array().unwrap().iter().any(|c| c["name"] == "Ashnod's Altar"));
    let mut i = index();
    let map = roles::load(&path).unwrap();
    i.attach_roles(&map).unwrap();
    let q = Query { roles: vec!["ramp".into(), "sac-outlet".into()], ..Query::default() };
    assert!(
        i.search(&q, None).unwrap().0.iter().all(|n| q.roles.iter().all(|r| i.roles(*n).unwrap().roles.contains(r)))
    );
    let mut stale = map;
    stale.pop_first();
    assert!(i.attach_roles(&stale).is_err());
    assert!(i.roles(i.lookup("Counterspell")[0]).unwrap().roles.contains(&"counter".into()));
}

#[test]
fn usage_errors_and_validation_reject_missed_thresholds() {
    let e = Env::new();
    let err = e.find(&["--role", "not-a-role"]).unwrap_err();
    assert!(matches!(err, FindError::Usage(_)));
    for role in IDS {
        assert!(err.to_string().contains(role));
    }
    for args in
        [vec![], vec!["--rules", "--stats"], vec!["--show"], vec!["--gold", "x", "--rules"], vec!["--rules", "--json"]]
    {
        assert!(e.command(&args).is_err(), "{args:?}");
    }
    e.command(&["--rules"]).unwrap();
    let i = index();
    let id = &card(&i, "Counterspell").raw.oracle_id;
    let gold = e.0.join("gold.toml");
    std::fs::write(
        &gold,
        format!("[[card]]\nname='Counterspell'\noracle_id='{id}'\nroles=['counter']\nprimary='counter'\n"),
    )
    .unwrap();
    let args = ["--validate", "--gold", gold.to_str().unwrap(), "--json"];
    let (report, passed) = e.command(&args).unwrap();
    assert!(passed);
    let v: Value = serde_json::from_str(&report).unwrap();
    assert_eq!(v["hand_micro"]["tp"], 1);
    assert_eq!(v["certain_micro"]["tp"], 1);
    std::fs::write(
        &gold,
        format!("[[card]]\nname='Counterspell'\noracle_id='{id}'\nroles=[]\nprimary=''\nnot_roles=['counter']\n"),
    )
    .unwrap();
    let (report, passed) = e.command(&args).unwrap();
    assert!(!passed);
    let v: Value = serde_json::from_str(&report).unwrap();
    assert_eq!(v["certain_micro"]["fp"], 1);
    assert_eq!(v["certain_not_roles"].as_array().unwrap().len(), 1);
}

#[test]
fn functional_context_does_not_confuse_untap_landfall_or_incidental_costs() {
    let i = index();
    for (name, role) in [
        ("Acrobatic Leap", "removal"),
        ("Arachnoid Adaptation", "removal"),
        ("Caustic Crawler", "wipe"),
        ("Silverblade Paladin", "anthem"),
        ("Court of Ambition", "stax"),
        ("Decoy Gambit", "stax"),
        ("Ob Nixilis, the Adversary", "stax"),
        ("Beseech the Mirror", "ramp"),
        ("Beseech the Mirror", "draw"),
        ("Fblthp, Lost on the Range", "selection"),
    ] {
        assert!(!classify(&i, name).roles.iter().any(|r| r == role), "{name} -> {role}");
    }
    for (name, role) in [
        ("Abduction", "removal"),
        ("Narcolepsy", "removal"),
        ("Loyal Warhound", "ramp"),
        ("Chaos Warp", "removal"),
        ("Overkill", "removal"),
        ("Nibelheim Aflame", "wipe"),
        ("Mystic Confluence", "draw"),
        ("Ad Nauseam", "draw"),
        ("Underworld Breach", "recursion"),
        ("Otawara, Soaring City", "removal"),
        ("Rooftop Assassin", "lifegain"),
        ("Thanos, the Mad Titan", "lifegain"),
        ("Deadbridge Chant", "recursion"),
        ("Deadbridge Chant", "reanimate"),
    ] {
        assert!(classify(&i, name).roles.iter().any(|r| r == role), "{name} -> {role}");
    }
}

#[test]
fn prominence_puts_main_effects_before_their_riders() {
    let i = index();
    for (name, expected) in [
        ("Ashnod's Altar", vec!["ramp", "sac-outlet"]),
        ("Mana Drain", vec!["counter", "ramp"]),
        ("Twinflame", vec!["copy", "tokens"]),
        ("Sinister Monolith", vec!["drain", "draw", "lifegain"]),
        ("Akroma's Will", vec!["protection", "anthem", "evasion"]),
        ("Whispersilk Cloak", vec!["evasion", "protection"]),
    ] {
        let got = classify(&i, name);
        assert_eq!(got.roles, expected, "{name}");
        assert_eq!(got.primary, expected[0], "{name}");
    }
}

#[test]
fn recall_translation_excludes_self_punishment_and_preserves_effect_tags() {
    let (roles, reason) = roles::tag_roles("vaultping", &Value::Bool(true));
    assert!(roles.is_empty());
    assert!(reason.contains("own controller"));
    assert_eq!(roles::tag_roles("bartist", &Value::Bool(true)).0, ["drain"]);
    assert!(roles::tag_roles("fill", &Value::String("dispute".into())).0.is_empty());
    assert!(roles::tag_roles("xtutor", &Value::Bool(true)).0.is_empty());
    assert_eq!(roles::tag_roles("prot", &Value::String("blink".into())).0, ["blink"]);
}

#[test]
fn audited_catalog_patterns_and_real_decoys() {
    let i = index();
    let classifier = Classifier::new().unwrap();
    let cases: &[(&str, &[&str])] = &[
        ("Springjack Pasture", &["fixing", "ramp", "sac-outlet", "tokens"]),
        ("Zurgo Stormrender", &["drain", "draw", "tokens"]),
        ("Ghirapur Orrery", &["draw", "ramp"]),
        ("Alabaster Wall", &["protection"]),
        ("Pyretic Charge", &["anthem", "draw"]),
        ("Staff of Titania", &["ramp", "tokens"]),
        ("Curse of Vengeance", &["draw", "lifegain"]),
        ("Marchesa's Emissary", &["counters"]),
        ("Heralds of Tzeentch", &["draw"]),
        ("Scavenger Regent // Exude Toxin", &["wipe"]),
        ("Windfall", &["draw"]),
        ("Baleful Beholder", &["anthem", "evasion", "removal"]),
        ("Isolation at Orthanc", &["removal"]),
        ("He Who Hungers", &["discard", "recursion", "sac-outlet"]),
        ("Riding the Dilu Horse", &["evasion"]),
        ("Baylen, the Haymaker", &["counters", "draw", "fixing", "ramp"]),
        ("Gigapede", &["recursion"]),
        ("Fatal Mutation", &["removal"]),
        ("Lord Windgrace", &["draw", "ramp", "recursion"]),
        ("Serra Aviary", &["anthem"]),
        ("Gandalf, Spark Starter", &["removal"]),
        ("Saheeli, the Gifted", &["ramp", "tokens"]),
        ("Struggle for Sanity", &[]),
        ("Mirror of Life Trapping", &["blink"]),
        ("Decree of Pain", &["draw", "wipe"]),
        ("Orzhov Racketeers", &["discard", "tokens"]),
        ("Fearless Swashbuckler", &["draw"]), // C8: haste alone is not anthem.
        ("Aether Barrier", &["stax"]),
        ("Land Equilibrium", &["stax"]),
        ("Insatiable Frugivore", &["anthem", "evasion"]),
        ("Double Negative", &["counter"]),
        ("Marrow-Gnawer", &["anthem", "evasion", "sac-outlet", "tokens"]),
        ("Hunting Drake", &["removal"]),
        ("Argothian Elder", &["ramp"]),
        ("Collective Inferno", &["finisher"]),
        ("Naga Vitalist", &["fixing", "ramp"]),
        ("Vedalken Infuser", &["counters"]),
        ("Deathgazer", &["removal"]),
        ("Summoned Dromedary", &["recursion"]),
        ("Become the Pilot", &["evasion", "removal"]),
        ("Tributary Instructor", &["counters", "draw"]),
        ("Flux", &["selection"]),
        ("Magus of the Scroll", &["removal"]),
        ("Debt to the Kami", &["removal"]),
        ("Sword of Hearth and Home", &["blink", "fixing", "protection", "ramp"]),
        ("Void Beckoner", &["counters"]),
        ("Hugs, Grisly Guardian", &["draw", "ramp"]),
        ("Unassuming Sage", &[]),
        ("Ruin Processor", &["lifegain"]),
        ("Trolls of Tel-Jilad", &["protection"]),
        ("Óin the Brave", &["selection"]),
        ("Kinjalli's Sunwing", &["stax"]),
        ("Blot Out", &["removal"]),
        ("Niv-Mizzet, Guildpact", &["draw", "lifegain", "removal"]),
        ("Flame Wave", &["wipe"]),
        ("Peace and Quiet", &["removal"]),
        ("Venerated Rotpriest", &[]),
        ("Dread Defiler", &["drain"]),
        ("Skeletal Scrying", &["draw"]),
        ("Astarion, the Decadent", &["drain", "lifegain"]),
        ("Overgrown Arch", &["lifegain", "selection"]),
        ("Shellshock", &["wipe"]),
        ("Missy", &["drain", "draw", "reanimate"]),
        ("Sealed Fate", &[]),
        ("Vow of Lightning", &["stax"]),
        ("Minds Aglow", &["draw"]),
        ("Depth Defiler", &["draw", "removal"]),
    ];
    for (name, expected) in cases {
        let a = classifier.classify(card(&i, name)).unwrap();
        let mut got: Vec<_> = a.roles.iter().map(String::as_str).collect();
        got.sort();
        assert_eq!(&got, expected, "{name}: {a:?}");
    }
}

#[test]
fn exact_certainty_templates_and_incidental_near_matches() {
    let i = index();
    for (name, role, certain) in [
        ("Fyndhorn Elves", "ramp", true),
        ("Delighted Halfling", "ramp", false),
        ("Counterspell", "counter", true),
        ("Demonic Tutor", "tutor", true),
        ("Diabolic Intent", "tutor", true),
        ("Vampiric Tutor", "tutor", false),
        ("Tidings", "draw", true),
        ("Precognitive Perception", "draw", true),
        ("Cosmos Elixir", "draw", false),
        ("Rhox War Monk", "lifegain", true),
        ("Bre of Clan Stoutarm", "lifegain", false),
    ] {
        assert_eq!(classify(&i, name).evidence[role].certain, certain, "{name} {role}");
    }
    for name in [
        "Unfulfilled Desires",
        "Immersturm Predator",
        "My Precious // Allure of Power",
        "Springjack Pasture",
        "Rashida Scalebane",
    ] {
        assert!(classify(&i, name).needs_llm, "ambiguous/risky roles must be routed: {name}");
    }
}

#[test]
fn certainty_audit_secondary_effects_have_real_positive_and_negative_text() {
    let i = index();
    for (name, role, present) in [
        ("Tablet of Discovery", "draw", true),
        ("Harsh Deceiver", "draw", false),
        ("Extraction Integrant", "wipe", false),
        ("Teferi's Response", "removal", true),
        ("Beseech the Mirror", "removal", false),
        ("Coastal Discovery", "counters", true),
        ("Bloodcrazed Paladin", "counters", false),
        ("Pearl-Ear, Imperial Advisor", "ramp", true),
        ("Moltensteel Dragon", "ramp", false),
        // 3c: "reveals their hand, then discards each card with the same name as a card spliced onto that spell" is a
        // splice rider, not a main or repeatable effect, so it gives no discard (roles_gold.toml labelling rule: incidental
        // effects do not count; the blind 3c gold label for Minamo's Meddling is `counter` only).
        ("Minamo's Meddling", "discard", false),
        ("Wild Guess", "discard", false),
        ("Render Silent", "stax", true),
        ("Decree of Pain", "stax", false),
        ("Muddle the Mixture", "tutor", true),
        ("Mental Journey", "tutor", false),
        ("Illicit Shipment", "copy", true),
        ("Emeritus of Conflict // Lightning Bolt", "copy", false),
        ("Night Nurse, Healer of Heroes", "recursion", true),
        ("Fact or Fiction", "recursion", false),
        ("Statute of Denial", "selection", false),
        ("Ponder", "selection", true),
    ] {
        assert_eq!(classify(&i, name).roles.iter().any(|r| r == role), present, "{name} {role}");
    }
}

#[test]
fn audit_is_seeded_gold_excluding_legal_without_replacement_and_independent_of_side_tables() {
    let e = Env::new();
    let i = index();
    let excluded = card(&i, "Counterspell");
    let gold = format!(
        "[[card]]\nname='Counterspell'\noracle_id='{}'\nroles=['counter']\nprimary='counter'\n",
        excluded.raw.oracle_id
    );
    std::fs::write(e.0.join("data/knowledge/roles_gold.toml"), &gold).unwrap();
    // No roles.json exists: audit must classify fresh and avoid writing any artifacts.
    let (a, ok) = e.command(&["--audit", "--seed", "0", "--n", "80"]).unwrap();
    assert!(ok);
    assert_eq!(a, e.command(&["--audit", "--seed", "0", "--n", "80"]).unwrap().0);
    assert_ne!(a, e.command(&["--audit", "--seed", "1", "--n", "80"]).unwrap().0);
    let sampled: Vec<_> = a.lines().filter(|l| l.starts_with('[')).collect();
    assert_eq!(sampled.len(), 80);
    let mut ids = std::collections::BTreeSet::new();
    for row in sampled {
        let id = row.split(" | ").nth(1).unwrap();
        assert!(ids.insert(id));
        assert_ne!(id, excluded.raw.oracle_id);
        assert_eq!(i.cards[i.by_oracle_id(id).unwrap() as usize].legal, knowledge::Legal::Legal);
    }
    let certain = e.command(&["--audit", "--rule", "mana", "--certain", "--n", "999"]).unwrap().0;
    assert!(certain.contains("ramp: mana certain=true"));
    assert!(certain.contains("Oracle face="));
    assert!(!e.0.join("data/knowledge/roles.json").exists());
    for args in [
        vec!["--audit", "--n", "0"],
        vec!["--audit", "--n", "-1"],
        vec!["--rules", "--seed", "0"],
        vec!["--audit", "--seed", "0", "--seed", "1"],
        vec!["--audit", "--rule", "missing"],
        vec!["--audit", "--json"],
        vec!["--stats", "--certain"],
    ] {
        assert!(e.command(&args).is_err(), "{args:?}");
    }
}

#[test]
fn rules_final_gate_includes_llm_domain_roles_and_cannot_be_improved_by_overrides() {
    let e = Env::new();
    e.command(&["--rules"]).unwrap();
    let i = index();
    let gold = format!(
        "[[card]]\nname='Counterspell'\noracle_id='{}'\nroles=['counter','finisher']\nprimary='counter'\n",
        card(&i, "Counterspell").raw.oracle_id
    );
    std::fs::write(e.0.join("data/knowledge/roles_gold.toml"), gold).unwrap();
    // Other old gates all pass: the missing LLM-domain role must now fail rules-final recall.
    let (out, passed) = e.command(&["--validate", "--json"]).unwrap();
    let v: Value = serde_json::from_str(&out).unwrap();
    assert!(!passed);
    assert_eq!(v["rules_final_cards"], 1);
    assert_eq!(v["rules_final_micro"], json!({"tp":1,"fp":0,"missed":1}));
    assert_eq!(v["failures"], json!(["rules-final recall < 0.85"]));
    std::fs::write(
        e.0.join("data/knowledge/roles_overrides.toml"),
        "[[card]]\nname='Counterspell'\nroles=['counter','finisher']\nnote='cannot fix rule score'\n",
    )
    .unwrap();
    e.command(&["--rules"]).unwrap();
    let (out, passed) = e.command(&["--validate", "--json"]).unwrap();
    assert!(!passed);
    assert_eq!(serde_json::from_str::<Value>(&out).unwrap()["rules_final_micro"], v["rules_final_micro"]);
}

#[test]
fn convention_clauses_c1_through_c4_use_real_oracle_text() {
    let i = index();
    for (name, role, present) in [
        ("Gold-Forged Thopteryx", "protection", true),
        ("Coppercoat Vanguard", "protection", true),
        ("Coppercoat Vanguard", "anthem", true),
        ("Combat Research", "protection", true),
        ("Tomakul Honor Guard", "protection", false),
        ("Whip of Erebos", "lifegain", true),
        ("Whip of Erebos", "anthem", false),
        ("Tireless Tracker", "draw", true),
        ("Tireless Tracker", "tokens", true),
        ("Trail of Evidence", "draw", true),
        ("Thraben Inspector", "tokens", true),
        ("Thraben Inspector", "draw", false),
        ("Hard Evidence", "draw", false),
        ("Hard Evidence", "tokens", true),
        ("Gilded Goose", "tokens", false),
        ("Gilded Goose", "lifegain", true),
        ("Voldaren Epicure", "tokens", false),
        ("Restless Anchorage", "tokens", false),
        ("Restless Anchorage", "counters", true),
        ("Veronica, Dissident Scribe", "tokens", false),
        ("Veronica, Dissident Scribe", "draw", true),
        ("Smothering Tithe", "tokens", true),
        ("Smothering Tithe", "ramp", true),
        ("Inspiring Roar", "counters", true),
        ("Inspiring Roar", "anthem", true),
        ("Shalai, Voice of Plenty", "anthem", true),
        ("Travel Preparations", "anthem", false),
        ("Venerated Rotpriest", "counters", false),
        ("Aether Hub", "counters", false),
        ("Meren of Clan Nel Toth", "counters", false),
        ("Radstorm", "counters", true),
        ("Nuclear Fallout", "counters", false),
        ("Mikaeus, the Unhallowed", "anthem", true),
        ("Pollenbright Druid", "counters", true),
        ("Dreadhorde Invasion", "tokens", true),
        ("Dreadhorde Invasion", "counters", true),
        ("Lazotep Reaver", "tokens", true),
        ("Lazotep Reaver", "counters", false),
        ("Refurbish", "recursion", true),
        ("Refurbish", "reanimate", false),
        ("Resurgent Belief", "recursion", true),
        ("Resurgent Belief", "reanimate", false),
        ("Dance of the Manse", "recursion", true),
        ("Dance of the Manse", "reanimate", false),
        ("Repair and Recharge", "recursion", true),
        ("Repair and Recharge", "reanimate", false),
        ("Repair and Recharge", "tokens", false),
        ("Moment of Reckoning", "recursion", true),
        ("Moment of Reckoning", "reanimate", true),
        ("Zombify", "recursion", false),
        ("Zombify", "reanimate", true),
        ("Turntimber Symbiosis // Turntimber, Serpentine Wood", "reanimate", false),
    ] {
        assert_eq!(classify(&i, name).roles.iter().any(|r| r == role), present, "{name} {role}");
    }
}

#[test]
fn round_three_precision_audit_regressions() {
    let i = index();
    let cases: &[(&str, &[&str])] = &[
        ("Moldgraf Millipede", &["mill"]),
        ("Armed Response", &["removal"]),
        ("Mount Doom", &["drain", "fixing", "wipe"]),
        ("Guan Yu, Sainted Warrior", &["recursion"]),
        ("Summon: Knights of Round", &["anthem", "counters", "protection", "tokens"]),
        ("Aeronaut Admiral", &["anthem", "evasion"]),
        ("It That Betrays", &["reanimate", "removal"]),
        ("Frost Titan", &["removal"]),
        ("Kyren Negotiations", &["drain"]),
        ("Clamavus", &["anthem"]),
        ("Vraska, the Cutting Glare", &["removal"]),
        ("Enigma Sphinx", &["draw", "recursion"]),
        ("Pull Through the Weft", &["ramp", "recursion"]),
        ("Confessor", &["lifegain"]),
        ("Polymorphist's Jest", &["wipe"]),
        ("Lady Sun", &["removal"]),
        ("Darksteel Mutation", &["removal"]),
        ("Instill Furor", &["removal"]),
        ("Seismic Shudder", &["wipe"]),
        ("Lush Growth", &["fixing"]),
        ("Dack Fayden, Helping Hand", &[]),
        ("Turntimber Symbiosis // Turntimber, Serpentine Wood", &["selection"]),
        ("Twisted Fates", &["anthem", "counters", "removal"]),
        ("Titania's Song", &["stax"]),
        ("Sigurd, Jarl of Ravensthorpe", &["counters", "lifegain"]),
        ("Moment of Reckoning", &["reanimate", "recursion", "removal"]),
        ("Soulquake", &["recursion", "wipe"]),
        ("Willow Satyr", &["removal"]),
        ("Syr Konrad, the Grim", &["drain", "mill"]),
        ("Tenured Oilcaster", &["mill"]),
        ("Tawnos, Solemn Survivor", &["copy", "mill", "sac-outlet", "tokens"]),
        ("Highland Berserker", &["anthem"]),
        ("Broodlord", &["counters"]),
        ("Blossom Dryad", &["ramp"]),
        ("Icefeather Aven", &["removal"]),
        // 3a: the fight is the main effect; the conditional +1/+1 counter on the creature that fights is a rider on a one-shot
        // spell, which the labelling rule ("MAIN or REPEATABLE effect", roles_gold.toml header) and the blind 3a gold
        // labels (Ancient Animus, Savage Stomp) do not count. Convention 4's one-shot case is Arbor Armament, where the
        // counter is the main effect.
        ("Duel for Dominance", &["removal"]),
        ("Loki, the Deceiver", &["copy", "draw", "tokens"]),
        ("Legerdemain", &["removal"]),
        ("Shadow of Doubt", &["stax"]),
        ("Widespread Panic", &["stax"]),
        ("Midsummer Revel", &["tokens"]),
        ("Withering Wisps", &["wipe"]),
        ("Nashi, Moon Sage's Scion", &["draw"]),
        ("Lifegift", &["lifegain"]),
        ("The Lord of Pain", &["drain", "stax"]),
        ("Grisly Transformation", &["evasion"]), // C15: an aura cantrip is not draw.
        ("Golgari Charm", &["protection", "removal", "wipe"]),
        ("Bitter Reunion", &["draw"]), // C8: haste alone is not anthem.
        ("Dog Umbra", &["protection", "removal"]),
        ("Meletis Charlatan", &["copy"]),
        ("Chrome Steed", &[]),
        ("Gods' Eye, Gate to the Reikai", &["tokens"]),
        ("Abyssal Nightstalker", &["discard"]),
        ("Acclaimed Contender", &["selection"]),
        ("Keldon Strike Team", &["tokens"]), // C8: haste alone is not anthem.
        ("Grismold, the Dreadsower", &["counters", "tokens"]),
        ("Cybernetica Datasmith", &["draw", "tokens"]),
        ("Adéwalé, Breaker of Chains", &["recursion", "selection"]),
        ("Inspiring Paladin", &["anthem"]),
        // 3c: its fade-counter activation makes an opponent exile a card from their hand, read by the hand-exile rule as
        // hand disruption (a discard, the 3c gold label); the fade counters are still not `counters`.
        ("Parallax Nexus", &["discard"]),
        ("Tymaret, the Murder King", &["drain", "recursion", "sac-outlet"]),
        ("Celestial Mantle", &["lifegain"]),
        ("Fire Shrine Keeper", &["removal"]),
        ("Destined Confrontation", &["wipe"]),
        ("Dream Leash", &["removal"]),
        ("Zhao, the Moon Slayer", &["stax"]),
        ("Rising Waters", &["stax"]),
        ("Library", &["draw", "fixing", "tokens"]),
        ("Phyrexian Boon", &["removal"]),
        ("Ragged Recluse // Odious Witch", &["drain", "lifegain"]),
        ("The Flesh Is Weak", &["anthem", "counters", "wipe"]),
    ];
    let classifier = Classifier::new().unwrap();
    for (name, expected) in cases {
        let a = classifier.classify(card(&i, name)).unwrap();
        let mut got: Vec<_> = a.roles.iter().map(String::as_str).collect();
        got.sort();
        assert_eq!(&got, expected, "{name}: {a:?}");
    }
}

#[test]
fn non_deck_cards_remain_searchable_but_are_excluded_from_role_catalog_and_audits() {
    let e = Env::new();
    let mut i = index();
    let map = roles::generate(&i, "").unwrap();
    for name in ["Spinny Ride", "Unhinged Beast Hunt"] {
        let c = card(&i, name);
        assert!(!roles::is_deck_card(c));
        assert!(!map.contains_key(&c.raw.oracle_id));
    }
    let stats = roles::stats(&i, &map);
    assert_eq!(stats.skipped, 2);
    assert_eq!(stats.total, i.cards.len() - 2);
    i.attach_roles(&map).unwrap();
    for name in ["Spinny Ride", "Unhinged Beast Hunt"] {
        assert!(i.roles(i.lookup(name)[0]).unwrap().roles.is_empty());
    }
    e.command(&["--rules"]).unwrap();
    assert!(e.command(&["--stats"]).unwrap().0.contains("SKIPPED: 2"));
    assert!(e.command(&["--show", "Spinny Ride"]).unwrap().0.contains("excluded from roles"));
    assert!(e.find(&["--name", "Spinny Ride"]).is_ok());
    let audit = roles::audit(&i, "card=[]", 611, 9999, None, false).unwrap();
    assert!(!audit.contains("Spinny Ride"));
    assert!(!audit.contains("Unhinged Beast Hunt"));
    assert!(roles::generate(&i, "[[card]]\nname='Spinny Ride'\nroles=[]\nnote='invalid'\n").is_err());
    let mut stale = map.clone();
    let removed = card(&i, "Counterspell").raw.oracle_id.clone();
    stale.remove(&removed);
    stale.insert(card(&i, "Spinny Ride").raw.oracle_id.clone(), Assignment::default());
    assert!(i.attach_roles(&stale).is_err(), "equal count must not mask a missing deck card");
    assert_eq!(i.roles(i.lookup("Counterspell")[0]).unwrap().roles, ["counter"]);
}

fn rulings_index() -> Index {
    let e = Env::new();
    let path = e.0.join("data/knowledge/oracle.json");
    let mut doc: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let extra: Value = serde_json::from_str(include_str!("fixtures/roles_rulings.json")).unwrap();
    doc["cards"].as_array_mut().unwrap().extend(extra["cards"].as_array().unwrap().iter().cloned());
    doc["meta"]["count"] = json!(doc["cards"].as_array().unwrap().len());
    std::fs::write(&path, doc.to_string()).unwrap();
    Index::load(&path).unwrap()
}

#[test]
fn approved_rulings_and_shared_effect_vocabulary_use_real_text() {
    let i = rulings_index();
    for (name, yes, no) in [
        ("Twinflame", vec!["copy", "tokens"], vec![]),
        ("Smothering Tithe", vec!["tokens", "ramp"], vec![]),
        ("Revel in Riches", vec!["tokens", "ramp"], vec![]),
        ("Undercity Dire Rat", vec!["tokens"], vec!["ramp"]),
        ("Leech Collector // Bloodletting", vec!["lifegain", "drain"], vec!["copy"]),
        ("Syphon Mind", vec!["draw", "discard"], vec![]),
        ("Blightning", vec!["discard"], vec![]),
        ("Rise of the Eldrazi", vec!["draw"], vec![]),
        ("Elder Owyn Lyons", vec!["protection", "recursion"], vec![]),
        ("Skeletal Swarming", vec!["anthem"], vec![]),
        ("Grave Exchange", vec!["recursion", "removal"], vec![]),
        ("Aura Shards", vec!["removal"], vec![]),
        ("Hatchet Bully", vec!["removal"], vec!["counters"]),
        ("Laboratory Maniac", vec!["finisher"], vec!["draw"]),
        ("Together Forever", vec!["counters"], vec![]),
        ("Imi Statue", vec!["stax"], vec![]),
        ("Keldon Flamesage", vec!["draw"], vec!["selection"]),
        ("Noxious Revival", vec!["recursion"], vec![]),
        ("Sedgemoor Witch", vec!["tokens"], vec!["lifegain"]),
        ("Chainer, Dementia Master", vec!["reanimate"], vec!["wipe"]),
        ("Cruel Grimnarch", vec!["discard"], vec!["stax"]),
    ] {
        let a = classify(&i, name);
        for role in yes {
            assert!(a.roles.iter().any(|r| r == role), "{name}: missing {role}: {a:?}");
        }
        for role in no {
            assert!(!a.roles.iter().any(|r| r == role), "{name}: unexpected {role}: {a:?}");
        }
    }
    let copy = classify(&i, "Twinflame");
    assert_eq!(copy.primary, "copy");
    let prepare = classify(&i, "Leech Collector // Bloodletting");
    assert_eq!(prepare.evidence["lifegain"].face, Some(0));
    assert_eq!(prepare.evidence["lifegain"].line, Some(0));
    assert!(roles::tag_roles("fill", &json!("dispute")).0.is_empty());
    assert!(roles::tag_roles("fill", &json!("dispute")).1.contains("additional-cost"));
    assert!(roles::tag_roles("xtutor", &json!(true)).0.is_empty());
    assert_eq!(roles::tag_roles("fill", &json!("entomb")).0, ["graveyard-fill"]);
    assert_eq!(roles::tag_roles("fill", &json!("stitcher")).0, ["mill"]);
    assert_eq!(roles::tag_roles("dredge", &json!(true)).0, ["mill"]);
}

#[test]
fn rejected_hits_and_same_line_roles_record_routing_without_changing_mana_exemptions() {
    use roles::RouteReason::*;
    let i = rulings_index();
    let a = classify(&i, "Victimize");
    assert!(a.needs_llm && a.route.contains(&RejectedHit), "Victimize: {a:?}");
    // 3b: a mana doubler is ramp, and the Aura that adds two mana of any combination of colours also fixes (the roles_gold.toml
    // definitions: ramp adds mana beyond a land drop, fixing produces 2+ colours or any colour; JD 2026-12-19: doublers are
    // ramp). Its mana hit is no longer rejected, so it needs no review.
    let a = classify(&i, "Dawn's Reflection");
    assert_eq!(a.roles, ["ramp", "fixing"], "{a:?}");
    assert!(!a.needs_llm && !a.route.contains(&RejectedHit), "{a:?}");
    let a = classify(&i, "Twinflame");
    assert!(a.route.contains(&SameLine), "{a:?}");
    let mana = classify(&i, "Phyrexian Altar");
    assert!(!mana.route.contains(&SameLine), "{mana:?}");
    let clue = classify(&i, "Tireless Tracker");
    assert!(!clue.route.contains(&SameLine), "{clue:?}");
    let s = roles::stats(&i, &roles::generate(&i, "").unwrap());
    assert!(s.legal_route_causes["RejectedHit"] > 0);
    assert!(s.legal_route_causes["SameLine"] > 0);
}

#[test]
fn metadata_rejects_stale_taxonomy_rules_oracle_count_and_optional_find_omits_roles() {
    let e = Env::new();
    e.command(&["--rules"]).unwrap();
    let path = e.0.join("data/knowledge/roles.json");
    let good = roles::load(&path).unwrap();
    for field in ["taxonomy", "rules_fnv", "oracle_fnv", "count"] {
        // rewritten through `bytes`, so the table hash stays right and only the one stale field differs
        let mut stale = good.clone();
        match field {
            "taxonomy" => stale.meta.taxonomy = "stale".into(),
            "rules_fnv" => stale.meta.rules_fnv = "stale".into(),
            "oracle_fnv" => stale.meta.oracle_fnv = "stale".into(),
            _ => stale.meta.count = 0,
        }
        std::fs::write(&path, roles::bytes(&stale).unwrap()).unwrap();
        let map = roles::load(&path).unwrap();
        assert!(index().attach_roles(&map).unwrap_err().contains("cardgen roles --rules"));
        assert!(e.find(&["--role", "draw"]).is_err());
        let out = knowledge::find_with_notes(&e.project(), &e.args(&["--name", "Counterspell", "--json"])).unwrap();
        let rows: Value = serde_json::from_str(&out.stdout()).unwrap();
        assert!(rows[0].get("roles").is_none() && rows[0].get("primary").is_none());
        assert_eq!(out.stderr().lines().count(), 1);
        assert!(out.stderr().contains("cardgen roles --rules"));
    }
    let (out, passed) = e.command(&["--lint"]).unwrap();
    assert!(!passed && out.contains("UNDOCUMENTED")); // a small fixture cannot satisfy catalog coverage
}

fn round5_synthetic(typ: &str, text: &str, mana: &[&str]) -> Assignment {
    let e = Env::new();
    let path = e.0.join("data/knowledge/oracle.json");
    std::fs::write(
        &path,
        json!({
            "meta": {"schema": knowledge::SCHEMA, "count": 1},
            "cards": [{"name": "Specimen", "oracle_id": "synthetic", "type_line": typ,
                "oracle_text": text, "produced_mana": mana}]
        })
        .to_string(),
    )
    .unwrap();
    let i = Index::load(&path).unwrap();
    Classifier::new().unwrap().classify(&i.cards[0]).unwrap()
}

#[test]
fn roleless_anthem_hits_cannot_excuse_an_unread_team_effect() {
    // Unnatural Growth's Oracle line: a real function absent from the accepted roles.
    let a = round5_synthetic(
        "Enchantment",
        concat!(
            "At the beginning of each combat, double the power and toughness of each creature ",
            "you control until end of turn."
        ),
        &[],
    );
    assert!(a.roles.is_empty() && a.route.contains(&roles::RouteReason::NoRole), "{a:?}");
}

#[test]
fn variable_mana_is_not_excused_as_a_one_mana_land() {
    // Gaea's Cradle.
    let a = round5_synthetic("Land", "{T}: Add {G} for each creature you control.", &["G"]);
    // 3b: a land that adds more than one mana is ramp ("Lands get roles only beyond tapping for one mana", roles_gold.toml);
    // the rejected one-mana hit still routes it to review.
    assert_eq!(a.roles, ["ramp"], "{a:?}");
    assert_eq!(a.evidence["ramp"].rule, "x-land", "{a:?}");
    assert!(a.route.contains(&roles::RouteReason::RejectedHit), "{a:?}");
}

#[test]
fn rejected_loot_needs_an_accepted_selection_role() {
    // Credit Voucher.
    let a = round5_synthetic(
        "Artifact",
        concat!(
            "{2}, {T}, Sacrifice this artifact: Shuffle any number of cards from your hand into your library, ",
            "then draw that many cards."
        ),
        &[],
    );
    assert!(a.route.contains(&roles::RouteReason::NoRole), "{a:?}");
    assert!(a.route.contains(&roles::RouteReason::RejectedHit), "{a:?}");
}

#[test]
fn ignore_prefixes_do_not_read_later_sentences() {
    // Cabal Therapy, then Plumb the Forbidden (only their first Oracle lines).
    let a = round5_synthetic(
        "Sorcery",
        concat!("Choose a nonland card name. Target player reveals their hand and discards all cards with that name."),
        &[],
    );
    // 3c: Cabal Therapy's second sentence is now read by the reveal-discard rule (the roles_gold.toml definition: discard
    // makes opponents discard; 3a gold labels it `discard`), so it no longer routes as an unread line.
    assert_eq!(a.roles, ["discard"], "{a:?}");
    assert_eq!(a.evidence["discard"].rule, "reveal-discard", "{a:?}");
    let a = round5_synthetic(
        "Instant",
        concat!(
            "As an additional cost to cast this spell, you may sacrifice one or more creatures. ",
            "When you do, copy this spell for each creature sacrificed this way."
        ),
        &[],
    );
    assert!(a.route.contains(&roles::RouteReason::NoRole), "{a:?}");
    assert!(a.route.contains(&roles::RouteReason::UnknownLine), "{a:?}");
}

#[test]
fn negative_toughness_auras_are_not_boilerplate() {
    // Dead Weight and Feebleness shaped auras: a negative toughness is real removal, a plain pump is boilerplate.
    for text in ["Enchant creature\nEnchanted creature gets -2/-2.", "Enchant creature\nEnchanted creature gets +2/-1."]
    {
        let a = round5_synthetic("Enchantment — Aura", text, &[]);
        assert!(a.route.contains(&roles::RouteReason::NoRole) || !a.roles.is_empty(), "{text}: {a:?}");
    }
    for text in ["Enchant creature\nEnchanted creature gets +1/+1.", "Enchant creature\nEnchanted creature gets +2/-0."]
    {
        let a = round5_synthetic("Enchantment — Aura", text, &[]);
        assert!(!a.route.contains(&roles::RouteReason::NoRole), "{text}: {a:?}");
    }
}

#[test]
fn two_produced_colors_require_fixing_or_review() {
    // Two independently ordinary tap abilities must still be checked together.
    let a = round5_synthetic("Land", "{T}: Add {G}.\n{T}: Add {W}.", &["G", "W"]);
    // 3b: separate one-colour taps on one land produce two colours: fixing by the roles_gold.toml definition (Pathways,
    // Verges), so the pair is read and accepted rather than left unread.
    assert_eq!(a.roles, ["fixing"], "{a:?}");
    assert_eq!(a.evidence["fixing"].rule, "dual-land", "{a:?}");
    for text in ["Flying, vigilance", "Ward {2}", "Equip {3}", "{T}: Add {C}."] {
        let a = round5_synthetic("Land", text, &[]);
        assert!(!a.route.contains(&roles::RouteReason::NoRole), "{text}: {a:?}");
    }
}

#[test]
fn approved_c7_through_c13_and_general_audit_vocabulary() {
    let i = rulings_index();
    for (name, yes, no) in [
        ("Viridian Acolyte", vec!["fixing"], vec!["ramp"]),
        ("Chromatic Star", vec!["fixing"], vec!["ramp", "draw"]),
        ("Chasm Guide", vec![], vec!["anthem"]),
        ("Rally the Monastery", vec!["tokens", "removal"], vec!["anthem"]),
        ("Infernal Scarring", vec![], vec!["draw"]),
        ("Llanowar Sentinel", vec![], vec!["tutor"]),
        ("Mercy Killing", vec!["removal"], vec!["tokens"]),
        ("Court of Cunning", vec!["draw"], vec![]),
        ("Salt Vampire", vec!["lifegain"], vec!["draw"]),
        ("Animist's Might", vec!["removal"], vec!["anthem", "ramp"]),
        ("Thud", vec!["removal"], vec!["drain"]),
        ("Riptide Gearhulk", vec!["removal"], vec![]),
        ("Desynchronization", vec!["wipe"], vec![]),
        ("Quirion Elves", vec!["ramp", "fixing"], vec![]),
        ("Thriving Grove", vec!["fixing"], vec!["ramp"]),
        ("Cosmic Rebirth", vec!["recursion", "reanimate"], vec![]),
        ("Practiced Scrollsmith", vec!["recursion"], vec![]),
        ("Ugin's Binding", vec!["removal", "wipe"], vec!["recursion"]),
        ("Aerial Assault", vec!["removal"], vec!["evasion"]),
    ] {
        let a = classify(&i, name);
        for role in yes {
            assert!(a.roles.iter().any(|r| r == role), "{name}: missing {role}: {a:?}");
        }
        for role in no {
            assert!(!a.roles.iter().any(|r| r == role), "{name}: unexpected {role}: {a:?}");
        }
    }
}

#[test]
fn approved_c14_through_c18_use_real_oracle_text() {
    let i = rulings_index();
    for (name, yes, no) in [
        // C14: 1 damage to each creature of one group sweeps it; a single targeted effect does not.
        ("Thundermaw Hellkite", vec!["wipe"], vec!["removal", "evasion", "drain"]),
        ("Breath of Darigaaz", vec!["wipe"], vec!["drain"]),
        // C15: an aura cantrip is not draw; a vehicle sacrificing itself to draw two still is.
        ("Ritual of Steel", vec![], vec!["draw"]),
        ("Daredevil Dragster", vec!["draw"], vec![]),
        // C16: one chosen colour is ramp, not fixing (a second colour beside it still fixes).
        ("Throne of Eldraine", vec!["ramp", "draw"], vec!["fixing"]),
        ("Coldsteel Heart", vec!["ramp"], vec!["fixing"]),
        ("Thriving Grove", vec!["fixing"], vec!["ramp"]),
        // C17: Scroll Rack is a hand filter.
        ("Scroll Rack", vec!["selection"], vec!["draw"]),
        // C18: Treasure makers are tokens and ramp, never fixing.
        ("Smothering Tithe", vec!["tokens", "ramp"], vec!["fixing"]),
        ("Dockside Extortionist", vec!["tokens", "ramp"], vec!["fixing"]),
    ] {
        let a = classify(&i, name);
        for role in yes {
            assert!(a.roles.iter().any(|r| r == role), "{name}: missing {role}: {a:?}");
        }
        for role in no {
            assert!(!a.roles.iter().any(|r| r == role), "{name}: unexpected {role}: {a:?}");
        }
    }
    // The wipe is decided by the rules alone, and Treasure's any-colour mana does not route its maker.
    assert!(!classify(&i, "Thundermaw Hellkite").needs_llm);
    for name in ["Smothering Tithe", "Dockside Extortionist"] {
        let a = classify(&i, name);
        assert!(!a.route.contains(&roles::RouteReason::NoRole), "{name}: {a:?}");
    }
}

#[test]
fn partial_sweeps_cantrips_and_chosen_colour_mana_general_shapes() {
    // C14: any group of creatures, any enter or activated sweep.
    for text in [
        "When this creature enters, it deals 1 damage to each attacking creature.",
        "{R}: This creature deals 1 damage to each tapped creature.",
    ] {
        let a = round5_synthetic("Creature — Elemental", text, &[]);
        assert!(a.roles.contains(&"wipe".into()), "{text}: {a:?}");
    }
    let a =
        round5_synthetic("Creature — Elemental", "When this creature enters, it deals 1 damage to any target.", &[]);
    assert!(!a.roles.contains(&"wipe".into()), "{a:?}");
    // C15: an equipment cantrip and a self-sacrifice draw replace themselves; a repeating draw does not.
    for text in ["When this Equipment enters, draw a card.", "{2}, Sacrifice this artifact: Draw a card."] {
        let typ = if text.contains("Equipment") { "Artifact — Equipment" } else { "Artifact" };
        assert!(!round5_synthetic(typ, text, &[]).roles.contains(&"draw".into()), "{text}");
    }
    let a = round5_synthetic("Artifact — Equipment", "Whenever equipped creature attacks, draw a card.", &[]);
    assert!(a.roles.contains(&"draw".into()), "{a:?}");
    // C16: one mana of the chosen colour on a land is not fixing either.
    let a = round5_synthetic(
        "Artifact",
        "As this artifact enters, choose a color.\n{T}: Add one mana of the chosen color.",
        &[],
    );
    assert!(a.roles.contains(&"ramp".into()) && !a.roles.contains(&"fixing".into()), "{a:?}");
    // C17: the draw-that-many wording of the same hand filter.
    let a = round5_synthetic(
        "Artifact",
        "{1}, {T}: Exile any number of cards from your hand face down, then draw that many cards.",
        &[],
    );
    assert!(a.roles.contains(&"selection".into()) && !a.roles.contains(&"draw".into()), "{a:?}");
    // C18: a Treasure maker whose tokens make WUBRG is not routed, but a real mana source with the same tokens is.
    let maker = "Whenever a creature dies, create a Treasure token. (It's an artifact with \"{T}, Sacrifice this \
                 token: Add one mana of any color.\")";
    let a = round5_synthetic("Enchantment", maker, &["W", "U", "B", "R", "G"]);
    assert!(!a.route.contains(&roles::RouteReason::NoRole) && !a.roles.contains(&"fixing".into()), "{a:?}");
}

#[test]
fn approved_c19_fixed_enter_draws_are_not_draw_and_the_round_two_gaps_are_closed() {
    let i = rulings_index();
    for (name, yes, no) in [
        // C19: one fixed card on entering is a cantrip; a variable count still is draw.
        ("Elvish Visionary", vec![], vec!["draw"]),
        ("Karn, Gilded Guardian", vec!["draw"], vec![]),
        // C14 with a player clause: the creatures of the group are still swept.
        ("Goblin Chainwhirler", vec!["wipe"], vec![]),
    ] {
        let a = classify(&i, name);
        for role in yes {
            assert!(a.roles.iter().any(|r| r == role), "{name}: missing {role}: {a:?}");
        }
        for role in no {
            assert!(!a.roles.iter().any(|r| r == role), "{name}: unexpected {role}: {a:?}");
        }
    }
    // the cantrip body is not an unread function: no NoRole route for a plain creature with it
    assert!(!classify(&i, "Elvish Visionary").needs_llm);
    // more shapes: dies and enters-or-dies, a conditional draw; not two cards, not repeatable, not a variable count
    for (text, draw) in [
        ("When this creature dies, draw a card.", false),
        ("When this creature enters or dies, you may draw a card.", false),
        ("When this creature enters, if you control a Forest, draw a card.", false),
        ("When this creature enters, draw two cards.", true),
        ("When this creature enters, draw a card for each creature you control.", true),
        ("When this creature dies, draw a card for each creature you control.", true),
        ("Whenever this creature enters or attacks, draw a card.", true),
        ("Whenever this creature attacks, draw a card.", true),
    ] {
        let a = round5_synthetic("Creature — Human", text, &[]);
        assert_eq!(a.roles.contains(&"draw".into()), draw, "{text}: {a:?}");
    }
    // a spell's draw is untouched by the permanent rule
    let a = round5_synthetic("Sorcery", "Draw two cards.", &[]);
    assert!(a.roles.contains(&"draw".into()), "{a:?}");
    // the chosen-colour shape is excused from the WUBRG route (Throne still routes through its rejected fixing hit)
    let a = round5_synthetic(
        "Artifact",
        "As this artifact enters, choose a color.\n{T}: Add one mana of the chosen color.",
        &["W", "U", "B", "R", "G"],
    );
    assert!(a.roles.contains(&"ramp".into()) && !a.route.contains(&roles::RouteReason::NoRole), "{a:?}");
    let throne = classify(&i, "Throne of Eldraine");
    assert!(
        !throne.roles.contains(&"fixing".into()) && throne.route.contains(&roles::RouteReason::RejectedHit),
        "{throne:?}"
    );
    // a real second colour on the card still routes
    let a =
        round5_synthetic("Land", "{T}: Add {G}.\n{T}: Add one mana of the chosen color.", &["W", "U", "B", "R", "G"]);
    assert!(a.roles.contains(&"fixing".into()), "{a:?}");
}

#[test]
fn treasure_pair_is_not_a_same_line_route() {
    let a = round5_synthetic("Enchantment", "Whenever an opponent draws a card, create a Treasure token.", &[]);
    assert!(a.roles.contains(&"tokens".into()) && a.roles.contains(&"ramp".into()), "{a:?}");
    assert!(!a.route.contains(&roles::RouteReason::SameLine), "{a:?}");
}

#[test]
fn metadata_only_reader_and_override_fingerprint_invalidation() {
    let e = Env::new();
    e.command(&["--rules"]).unwrap();
    let path = e.0.join("data/knowledge/roles.json");
    let map = roles::load(&path).unwrap();
    assert_eq!(roles::load_meta(&path).unwrap(), map.meta);
    let prefix = format!("{{\"meta\":{},\"cards\":invalid table", serde_json::to_string(&map.meta).unwrap());
    std::fs::write(&path, prefix).unwrap();
    assert_eq!(roles::load_meta(&path).unwrap(), map.meta); // intentionally never reads the table
    assert!(roles::load(&path).is_err());
    std::fs::write(
        e.0.join("data/knowledge/roles_overrides.toml"),
        "[[card]]\nname='Counterspell'\nroles=[]\nnote='changed'\n",
    )
    .unwrap();
    let changed = Index::load(&e.0.join("data/knowledge/oracle.json")).unwrap();
    assert!(map.check_meta(&changed).is_err());
    assert_ne!(roles::rules_hash(b""), roles::rules_hash(b"[[card]]\nname='Counterspell'\nroles=[]\nnote='changed'\n"));
    assert_eq!(roles::rules_hash(b""), roles::rules_hash(b"# comment\n\n")); // comments carry no content
}

#[test]
fn validation_scores_the_supplied_assignments() {
    let e = Env::new();
    let i = Index::load(&e.0.join("data/knowledge/oracle.json")).unwrap();
    let mut map = roles::generate(&i, "").unwrap();
    let id = &card(&i, "Counterspell").raw.oracle_id;
    let gold = format!("[[card]]\nname='Counterspell'\noracle_id='{id}'\nroles=['counter']\nprimary='counter'\n");
    let taxonomy = Taxonomy::parse(TAXONOMY).unwrap();
    let before = roles::validate(&e.project(), &i, &map, &gold, &taxonomy).unwrap();
    assert_eq!(before.gold_micro.tp, 1);
    map.get_mut(id).unwrap().roles.clear();
    map.get_mut(id).unwrap().primary.clear();
    map.get_mut(id).unwrap().evidence.clear();
    let after = roles::validate(&e.project(), &i, &map, &gold, &taxonomy).unwrap();
    assert_eq!(after.gold_micro.tp, 0);
    assert_eq!(after.gold_micro.missed, 1);
    assert_eq!(after.hand_micro.missed, 1);
}

#[test]
fn copy_never_cites_a_prepare_becomes_prepared_line() {
    let mut doc: Value = serde_json::from_str(include_str!("fixtures/roles_oracle.json")).unwrap();
    let record = doc["cards"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|c| c["name"] == "Emeritus of Conflict // Lightning Bolt")
        .unwrap();
    record["card_faces"][1]["oracle_text"] = json!("Copy target instant or sorcery spell.");
    let e = Env::new();
    let path = e.0.join("data/knowledge/oracle.json");
    std::fs::write(&path, doc.to_string()).unwrap();
    let i = Index::load(&path).unwrap();
    let c = card(&i, "Emeritus of Conflict // Lightning Bolt");
    let a = Classifier::new().unwrap().classify(c).unwrap();
    let evidence = &a.evidence["copy"];
    assert_eq!(evidence.face, Some(1));
    assert!(!c.lines()[evidence.line.unwrap()].1.contains("becomes prepared"));
}
