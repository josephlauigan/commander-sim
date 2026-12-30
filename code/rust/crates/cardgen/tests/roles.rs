//! Real Oracle text frozen in a tracked fixture; no network and no generated catalog required.
use cardgen::data::Project;
use cardgen::knowledge::{self, FindError, Index, Query};
use cardgen::roles::{self, Assignment, Classifier, IDS, RULES, Taxonomy};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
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
{"name":"Buried Alive","mana_cost":"{2}{B}","cmc":3.0,"type_line":"Sorcery","oracle_text":"Search your library for up to three creature cards, put them into your graveyard, then shuffle.","color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8203c621-a1a0-4865-8c9a-0d4064c86107"},
{"name":"Bruvac the Grandiloquent","mana_cost":"{2}{U}","cmc":3.0,"type_line":"Legendary Creature — Human Advisor","oracle_text":"If an opponent would mill one or more cards, they mill twice that many cards instead. (To mill a card, a player puts the top card of their library into their graveyard.)","power":"1","toughness":"4","colors":["U"],"color_identity":["U"],"keywords":["Mill"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"274b999f-f193-48fd-9a4a-0fdaf535e6c3","edhrec_rank":2106,"usd":"44.13","released_at":"2024-01-12","set":"rvr","rarity":"mythic","reserved":false},
{"name":"Rest in Peace","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Enchantment","oracle_text":"When this enchantment enters, exile all graveyards.\nIf a card or token would be put into a graveyard from anywhere, exile it instead.","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"087f9ad7-e74f-40e2-8102-1ed2925d0418","edhrec_rank":2323,"usd":"1.21","released_at":"2024-04-19","set":"big","rarity":"mythic","reserved":false},
{"name":"Golgari Grave-Troll","mana_cost":"{4}{G}","cmc":5.0,"type_line":"Creature — Troll Skeleton","oracle_text":"This creature enters with a +1/+1 counter on it for each creature card in your graveyard.\n{1}, Remove a +1/+1 counter from this creature: Regenerate this creature.\nDredge 6 (If you would draw a card, you may mill six cards instead. If you do, return this card from your graveyard to your hand.)","power":"0","toughness":"0","colors":["G"],"color_identity":["G"],"keywords":["Dredge","Regenerate","Mill"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"686f4a37-b5e4-46d4-9e0e-11794b2d12cd","edhrec_rank":2917,"usd":"2.12","released_at":"2024-01-12","set":"rvr","rarity":"rare","reserved":false},
{"name":"Dredge the Mire","mana_cost":"{3}{B}","cmc":4.0,"type_line":"Sorcery","oracle_text":"Each opponent chooses a creature card in their graveyard. Put those cards onto the battlefield under your control.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"10e286b0-7245-4c30-a7a9-6d4a9c49b0a7","edhrec_rank":11089,"usd":"0.33","released_at":"2020-04-17","set":"c20","rarity":"rare","reserved":false},
{"name":"Mind Grind","mana_cost":"{X}{U}{B}","cmc":2.0,"type_line":"Sorcery","oracle_text":"Each opponent reveals cards from the top of their library until they reveal X land cards, then puts all cards revealed this way into their graveyard. X can't be 0.","colors":["B","U"],"color_identity":["B","U"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"8965ca34-5ea2-4797-9093-5a8ee02bfa43","edhrec_rank":5871,"usd":"2.42","released_at":"2013-02-01","set":"gtc","rarity":"rare","reserved":false},
{"name":"Dark Confidant","mana_cost":"{1}{B}","cmc":2.0,"type_line":"Creature — Human Wizard","oracle_text":"At the beginning of your upkeep, reveal the top card of your library and put that card into your hand. You lose life equal to its mana value.","power":"2","toughness":"1","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"2068185c-1b50-47d0-aa3f-bf505d199428","edhrec_rank":1218,"usd":"4.36","released_at":"2025-06-13","set":"fin","rarity":"mythic","reserved":false},
{"name":"Grisly Salvage","mana_cost":"{B}{G}","cmc":2.0,"type_line":"Instant","oracle_text":"Reveal the top five cards of your library. You may put a creature or land card from among them into your hand. Put the rest into your graveyard.","colors":["B","G"],"color_identity":["B","G"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"a89ebf63-63c9-42cd-98b4-ec852cd9b0a8","edhrec_rank":1413,"usd":"0.29","released_at":"2025-04-11","set":"tdc","rarity":"common","reserved":false},
{"name":"Impulse","mana_cost":"{1}{U}","cmc":2.0,"type_line":"Instant","oracle_text":"Look at the top four cards of your library. Put one of them into your hand and the rest on the bottom of your library in any order.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"f6bd2902-7f8b-419e-bbc7-bcab0c1b7e01","edhrec_rank":2689,"usd":"0.10","released_at":"2023-01-13","set":"dmr","rarity":"common","reserved":false},
{"name":"Chainer, Nightmare Adept","mana_cost":"{2}{B}{R}","cmc":4.0,"type_line":"Legendary Creature — Human Minion","oracle_text":"Discard a card: You may cast a creature spell from your graveyard this turn. Activate only once each turn.\nWhenever a nontoken creature you control enters, if you didn't cast it from your hand, it gains haste until your next turn.","power":"3","toughness":"2","colors":["B","R"],"color_identity":["B","R"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"14f6fcb0-bed4-4a38-b7df-1e438d81bedb","edhrec_rank":1661,"usd":"0.83","released_at":"2021-06-18","set":"mh2","rarity":"rare","reserved":false},
{"name":"Thirst for Knowledge","mana_cost":"{2}{U}","cmc":3.0,"type_line":"Instant","oracle_text":"Draw three cards. Then discard two cards unless you discard an artifact card.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"939e6f71-185e-41f2-9d54-72cce06f1dce","edhrec_rank":1870,"usd":"0.24","released_at":"2026-11-13","set":"trc","rarity":"uncommon","reserved":false},
{"name":"Abhorrent Oculus","mana_cost":"{2}{U}","cmc":3.0,"type_line":"Creature — Eye","oracle_text":"As an additional cost to cast this spell, exile six cards from your graveyard.\nFlying\nAt the beginning of each opponent's upkeep, manifest dread. (Look at the top two cards of your library. Put one onto the battlefield face down as a 2/2 creature and the other into your graveyard. Turn it face up any time for its mana cost if it's a creature card.)","power":"5","toughness":"5","colors":["U"],"color_identity":["U"],"keywords":["Flying","Manifest","Manifest dread"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"b1a0e129-27f0-4a09-b00d-497e18777306","edhrec_rank":5730,"usd":"7.39","released_at":"2024-09-27","set":"dsk","rarity":"mythic","reserved":false},
{"name":"Write into Being","mana_cost":"{2}{U}","cmc":3.0,"type_line":"Sorcery","oracle_text":"Look at the top two cards of your library. Manifest one of those cards, then put the other on the top or bottom of your library. (To manifest a card, put it onto the battlefield face down as a 2/2 creature. Turn it face up any time for its mana cost if it's a creature card.)","colors":["U"],"color_identity":["U"],"keywords":["Manifest"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"4fc69345-4c1f-4113-8e1c-15b8e2e597fc","edhrec_rank":20753,"usd":"0.18","released_at":"2015-01-23","set":"frf","rarity":"common","reserved":false},
{"name":"Hellkite Tyrant","mana_cost":"{4}{R}{R}","cmc":6.0,"type_line":"Creature — Dragon","oracle_text":"Flying, trample\nWhenever this creature deals combat damage to a player, gain control of all artifacts that player controls.\nAt the beginning of your upkeep, if you control twenty or more artifacts, you win the game.","power":"6","toughness":"5","colors":["R"],"color_identity":["R"],"keywords":["Flying","Trample"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"d9b066ff-9519-415c-ae17-bfea703c9889","edhrec_rank":725,"usd":"4.91","released_at":"2024-12-02","set":"plst","rarity":"rare","reserved":false},
{"name":"Harmless Offering","mana_cost":"{2}{R}","cmc":3.0,"type_line":"Sorcery","oracle_text":"Target opponent gains control of target permanent you control.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"f5d32e5f-066b-42cf-8dd1-072a96275313","edhrec_rank":5270,"usd":"0.41","released_at":"2024-11-15","set":"fdn","rarity":"rare","reserved":false},
{"name":"Control Magic","mana_cost":"{2}{U}{U}","cmc":4.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nYou control enchanted creature.","colors":["U"],"color_identity":["U"],"keywords":["Enchant"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"cd0d7141-46d2-4aa3-bc77-6b3b4513803e","edhrec_rank":7032,"usd":"0.64","released_at":"2017-06-09","set":"cma","rarity":"uncommon","reserved":false},
{"name":"Pacifism","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature can't attack or block.","colors":["W"],"color_identity":["W"],"keywords":["Enchant"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"5f5e0b10-c8cf-450c-bfd3-bcb0528ec330","edhrec_rank":5243,"usd":"0.15","released_at":"2026-06-26","set":"msc","rarity":"common","reserved":false},
{"name":"Gilded Drake","mana_cost":"{1}{U}","cmc":2.0,"type_line":"Creature — Drake","oracle_text":"Flying\nWhen this creature enters, exchange control of this creature and up to one target creature an opponent controls. If you don't or can't make an exchange, sacrifice this creature. This ability still resolves if its target becomes illegal.","power":"3","toughness":"3","colors":["U"],"color_identity":["U"],"keywords":["Flying"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"7f06c098-6482-4bf3-a9a1-110d6d5b5703","edhrec_rank":2757,"usd":"226.19","released_at":"1998-10-12","set":"usg","rarity":"rare","reserved":true},
{"name":"Homeward Path","mana_cost":"","cmc":0.0,"type_line":"Land","oracle_text":"{T}: Add {C}.\n{T}: Each player gains control of all creatures they own.","colors":[],"color_identity":[],"keywords":[],"produced_mana":["C"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"cb8ec2e4-8223-4172-8f2c-37c918a573fa","edhrec_rank":1200,"usd":"18.92","released_at":"2016-11-11","set":"c16","rarity":"rare","reserved":false},
{"name":"Bribery","mana_cost":"{3}{U}{U}","cmc":5.0,"type_line":"Sorcery","oracle_text":"Search target opponent's library for a creature card and put that card onto the battlefield under your control. Then that player shuffles.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"6d194882-ca37-49bb-ac9f-a751c53850a8","edhrec_rank":3055,"usd":"5.70","released_at":"2023-08-04","set":"cmm","rarity":"mythic","reserved":false},
{"name":"Gonti, Lord of Luxury","mana_cost":"{2}{B}{B}","cmc":4.0,"type_line":"Legendary Creature — Aetherborn Rogue","oracle_text":"Deathtouch\nWhen Gonti enters, look at the top four cards of target opponent's library, exile one of them face down, then put the rest on the bottom of that library in a random order. You may cast that card for as long as it remains exiled, and mana of any type can be spent to cast that spell.","power":"2","toughness":"3","colors":["B"],"color_identity":["B"],"keywords":["Deathtouch"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"d5be0ff6-39d9-4f9f-a028-e62dc38463f2","edhrec_rank":2157,"usd":"0.38","released_at":"2024-04-19","set":"otc","rarity":"rare","reserved":false},
{"name":"Stoneforge Mystic","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Creature — Kor Artificer","oracle_text":"When this creature enters, you may search your library for an Equipment card, reveal it, put it into your hand, then shuffle.\n{1}{W}, {T}: You may put an Equipment card from your hand onto the battlefield.","power":"1","toughness":"2","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"358789f9-7d87-411d-919e-d597da665cbd","edhrec_rank":1095,"usd":"29.11","released_at":"2020-08-07","set":"2xm","rarity":"rare","reserved":false},
{"name":"Burgeoning","mana_cost":"{G}","cmc":1.0,"type_line":"Enchantment","oracle_text":"Whenever an opponent plays a land, you may put a land card from your hand onto the battlefield.","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"88cf4c1a-5863-45fc-b76d-7ad33b175b2b","edhrec_rank":902,"usd":"36.62","released_at":"2016-11-11","set":"c16","rarity":"rare","reserved":false},
{"name":"Green Sun's Zenith","mana_cost":"{X}{G}","cmc":1.0,"type_line":"Sorcery","oracle_text":"Search your library for a green creature card with mana value X or less, put it onto the battlefield, then shuffle. Shuffle Green Sun's Zenith into its owner's library.","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"0d96b60b-a060-48ee-bb83-93f1c4a10669","edhrec_rank":529,"usd":"28.65","released_at":"2022-07-08","set":"2x2","rarity":"rare","reserved":false},
{"name":"Cultivate","mana_cost":"{2}{G}","cmc":3.0,"type_line":"Sorcery","oracle_text":"Search your library for up to two basic land cards, reveal those cards, put one onto the battlefield tapped and the other into your hand, then shuffle.","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"8b755881-a72d-4e21-a369-d2924eb4585a","edhrec_rank":20,"usd":"0.41","released_at":"2026-11-13","set":"trc","rarity":"uncommon","reserved":false},
{"name":"Kindred Summons","mana_cost":"{5}{G}{G}","cmc":7.0,"type_line":"Instant","oracle_text":"Choose a creature type. Reveal cards from the top of your library until you reveal X creature cards of the chosen type, where X is the number of creatures you control of that type. Put those cards onto the battlefield, then shuffle the rest of the revealed cards into your library.","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"b488e75f-af9c-43e2-8aca-f269fa2c720e","edhrec_rank":2318,"usd":"0.80","released_at":"2026-01-23","set":"ecc","rarity":"rare","reserved":false},
{"name":"Hermit Druid","mana_cost":"{1}{G}","cmc":2.0,"type_line":"Creature — Human Druid","oracle_text":"{G}, {T}: Reveal cards from the top of your library until you reveal a basic land card. Put that card into your hand and all other cards revealed this way into your graveyard.","power":"1","toughness":"1","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"16f6438d-2a29-41cb-bf0c-4d02bd66112b","edhrec_rank":2278,"usd":"7.95","released_at":"2025-01-24","set":"inr","rarity":"rare","reserved":false},
{"name":"Courser of Kruphix","mana_cost":"{1}{G}{G}","cmc":3.0,"type_line":"Enchantment Creature — Centaur","oracle_text":"Play with the top card of your library revealed.\nYou may play lands from the top of your library.\nLandfall — Whenever a land you control enters, you gain 1 life.","power":"2","toughness":"4","colors":["G"],"color_identity":["G"],"keywords":["Landfall"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"46779609-4fa7-4fd2-b5b4-7d4d749339e6","edhrec_rank":1392,"usd":"2.10","released_at":"2023-08-04","set":"cmm","rarity":"rare","reserved":false},
{"name":"Kodama of the East Tree","mana_cost":"{4}{G}{G}","cmc":6.0,"type_line":"Legendary Creature — Spirit","oracle_text":"Reach\nWhenever another permanent you control enters, if it wasn't put onto the battlefield with this ability, you may put a permanent card with equal or lesser mana value from your hand onto the battlefield.\nPartner (You can have two commanders if both have partner.)","power":"6","toughness":"6","colors":["G"],"color_identity":["G"],"keywords":["Reach","Partner"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"cb1afab6-b9c8-4b9c-840b-24106523a783","edhrec_rank":1017,"usd":"4.49","released_at":"2020-11-20","set":"cmr","rarity":"rare","reserved":false},
{"name":"Sneak Attack","mana_cost":"{3}{R}","cmc":4.0,"type_line":"Enchantment","oracle_text":"{R}: You may put a creature card from your hand onto the battlefield. That creature gains haste. Sacrifice the creature at the beginning of the next end step.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"e7aee670-e6ac-4b3a-b3d1-7b7013db8f3d","edhrec_rank":1508,"usd":"11.45","released_at":"2023-01-13","set":"dmr","rarity":"mythic","reserved":false},
{"name":"Trumpeting Carnosaur","mana_cost":"{4}{R}{R}","cmc":6.0,"type_line":"Creature — Dinosaur","oracle_text":"Trample\nWhen this creature enters, discover 5.\n{2}{R}, Discard this card: It deals 3 damage to target creature or planeswalker.","power":"7","toughness":"6","colors":["R"],"color_identity":["R"],"keywords":["Discover","Trample"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"f2ef8bda-373d-4387-900d-0f1b6ccf72e9","edhrec_rank":1671,"usd":"2.57","released_at":"2023-11-17","set":"lci","rarity":"rare","reserved":false},
{"name":"Llanowar Elves","mana_cost":"{G}","cmc":1.0,"type_line":"Creature — Elf Druid","oracle_text":"{T}: Add {G}.","power":"1","toughness":"1","colors":["G"],"color_identity":["G"],"keywords":[],"produced_mana":["G"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"68954295-54e3-4303-a6bc-fc4547a4e3a3","edhrec_rank":54,"usd":"0.28","released_at":"2024-11-15","set":"fdn","rarity":"common","reserved":false},
{"name":"Silence","mana_cost":"{W}","cmc":1.0,"type_line":"Instant","oracle_text":"Your opponents can't cast spells this turn.","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"8aed54cb-d1bb-45ad-adbe-38e55d84ff31","edhrec_rank":387,"usd":"11.09","released_at":"2013-07-19","set":"m14","rarity":"rare","reserved":false},
{"name":"Grand Abolisher","mana_cost":"{W}{W}","cmc":2.0,"type_line":"Creature — Human Cleric","oracle_text":"During your turn, your opponents can't cast spells or activate abilities of artifacts, creatures, or enchantments.","power":"2","toughness":"2","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"c749f23c-40c0-4159-b84c-a70cbb062c14","edhrec_rank":256,"usd":"18.52","released_at":"2024-04-19","set":"big","rarity":"mythic","reserved":false},
{"name":"Festival","mana_cost":"{W}","cmc":1.0,"type_line":"Instant","oracle_text":"Cast this spell only during an opponent's upkeep.\nCreatures can't attack this turn.","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"8e594801-4a8d-4dcd-b328-7eb3de65cf90","edhrec_rank":24390,"usd":"0.41","released_at":"1994-08-01","set":"drk","rarity":"common","reserved":false},
{"name":"Echo of Eons","mana_cost":"{4}{U}{U}","cmc":6.0,"type_line":"Sorcery","oracle_text":"Each player shuffles their hand and graveyard into their library, then draws seven cards.\nFlashback {2}{U} (You may cast this card from your graveyard for its flashback cost. Then exile it.)","colors":["U"],"color_identity":["U"],"keywords":["Flashback"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"23d3e5fe-3f82-44cf-91a1-6646a12a0255","edhrec_rank":2565,"usd":"1.06","released_at":"2026-11-13","set":"trc","rarity":"mythic","reserved":false},
{"name":"Elixir of Immortality","mana_cost":"{1}","cmc":1.0,"type_line":"Artifact","oracle_text":"{2}, {T}: You gain 5 life. Shuffle this artifact and your graveyard into their owner's library.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"204b71fc-4d5f-40dd-903d-56c733171d84","edhrec_rank":1486,"usd":"0.92","released_at":"2021-04-23","set":"c21","rarity":"uncommon","reserved":false},
{"name":"Memory Jar","mana_cost":"{5}","cmc":5.0,"type_line":"Artifact","oracle_text":"{T}, Sacrifice this artifact: Each player exiles all cards from their hand face down and draws seven cards. At the beginning of the next end step, each player discards their hand and returns to their hand each card they exiled this way.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"eb9c9a34-88a8-4afe-a053-806f6b29834f","edhrec_rank":6833,"released_at":"2014-06-16","set":"vma","rarity":"mythic","reserved":true},
{"name":"Light Up the Stage","mana_cost":"{2}{R}","cmc":3.0,"type_line":"Sorcery","oracle_text":"Spectacle {R} (You may cast this spell for its spectacle cost rather than its mana cost if an opponent lost life this turn.)\nExile the top two cards of your library. Until the end of your next turn, you may play those cards.","colors":["R"],"color_identity":["R"],"keywords":["Spectacle"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"8d286376-f386-43ab-a9bd-8478fb9e2497","edhrec_rank":1251,"usd":"0.34","released_at":"2024-09-27","set":"dsc","rarity":"uncommon","reserved":false},
{"name":"Tolarian Winds","mana_cost":"{1}{U}","cmc":2.0,"type_line":"Instant","oracle_text":"Discard all the cards in your hand, then draw that many cards.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"686cce6e-18ec-45b0-8d2e-74fa353a905e","edhrec_rank":3097,"usd":"1.23","released_at":"2001-04-11","set":"7ed","rarity":"common","reserved":false},
{"name":"Winds of Change","mana_cost":"{R}","cmc":1.0,"type_line":"Sorcery","oracle_text":"Each player shuffles the cards from their hand into their library, then draws that many cards.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"f525cf10-e24c-4c46-9a13-6f8579d09d50","edhrec_rank":2470,"released_at":"2007-09-10","set":"me1","rarity":"uncommon","reserved":false},
{"name":"Maze of Ith","mana_cost":"","cmc":0.0,"type_line":"Land","oracle_text":"{T}: Untap target attacking creature. Prevent all combat damage that would be dealt to and dealt by that creature this turn.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"38a12bd7-4394-44a8-91a0-6a4ff7fa4f71","edhrec_rank":564,"usd":"9.16","released_at":"2023-01-13","set":"dmr","rarity":"rare","reserved":false},
{"name":"Claustrophobia","mana_cost":"{1}{U}{U}","cmc":3.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nWhen this Aura enters, tap enchanted creature.\nEnchanted creature doesn't untap during its controller's untap step.","colors":["U"],"color_identity":["U"],"keywords":["Enchant"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"62d8c8c8-bc24-42f2-9e2e-9efd08e47bb1","edhrec_rank":19452,"usd":"0.40","released_at":"2019-11-15","set":"gn2","rarity":"common","reserved":false},
{"name":"Seedborn Muse","mana_cost":"{3}{G}{G}","cmc":5.0,"type_line":"Creature — Spirit","oracle_text":"Untap all permanents you control during each other player's untap step.","power":"2","toughness":"4","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","game_changer":true,"legalities":{"commander":"legal"},"oracle_id":"463865bc-087e-477b-9e86-84e77f1ad931","edhrec_rank":290,"usd":"18.86","released_at":"2025-04-11","set":"tdc","rarity":"rare","reserved":false},
{"name":"Winter Orb","mana_cost":"{2}","cmc":2.0,"type_line":"Artifact","oracle_text":"As long as this artifact is untapped, players can't untap more than one land during their untap steps.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"1dcbd583-3388-4b34-a7cd-131648aa6abd","edhrec_rank":3487,"usd":"18.84","released_at":"2016-06-10","set":"ema","rarity":"rare","reserved":false},
{"name":"Frantic Search","mana_cost":"{2}{U}","cmc":3.0,"type_line":"Instant","oracle_text":"Draw two cards, then discard two cards. Untap up to three lands.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"16e015b2-f8a3-4b1a-80be-58a8f5fb5e8c","edhrec_rank":96,"usd":"0.55","released_at":"2026-11-13","set":"trc","rarity":"common","reserved":false},
{"name":"Freed from the Real","mana_cost":"{2}{U}","cmc":3.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature\n{U}: Tap enchanted creature.\n{U}: Untap enchanted creature.","colors":["U"],"color_identity":["U"],"keywords":["Enchant"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"03d32ace-dd99-48c6-bcae-9b915d041aef","edhrec_rank":1552,"usd":"7.10","released_at":"2018-03-16","set":"a25","rarity":"uncommon","reserved":false},
{"name":"Seedcradle Witch","mana_cost":"{G/W}","cmc":1.0,"type_line":"Creature — Elf Shaman","oracle_text":"{2}{G}{W}: Target creature gets +3/+3 until end of turn. Untap that creature.","power":"1","toughness":"1","colors":["G","W"],"color_identity":["G","W"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"278ea996-3094-4a76-b6e1-db1d002e5502","edhrec_rank":15410,"usd":"0.66","released_at":"2008-05-02","set":"shm","rarity":"uncommon","reserved":false},
{"name":"Act of Treason","mana_cost":"{2}{R}","cmc":3.0,"type_line":"Sorcery","oracle_text":"Gain control of target creature until end of turn. Untap that creature. It gains haste until end of turn. (It can attack and {T} this turn.)","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"9d08af23-9f4a-4097-9abc-3b17475ab744","edhrec_rank":4902,"usd":"0.28","released_at":"2024-01-12","set":"rvr","rarity":"common","reserved":false},
{"name":"Valley Floodcaller","mana_cost":"{2}{U}","cmc":3.0,"type_line":"Creature — Otter Wizard","oracle_text":"Flash\nYou may cast noncreature spells as though they had flash.\nWhenever you cast a noncreature spell, Birds, Frogs, Otters, and Rats you control get +1/+1 until end of turn. Untap them.","power":"2","toughness":"2","colors":["U"],"color_identity":["U"],"keywords":["Flash"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"4879c8f0-8832-4290-bc71-9838940f75cd","edhrec_rank":766,"usd":"4.32","released_at":"2024-08-02","set":"blb","rarity":"rare","reserved":false},
{"name":"Relentless Assault","mana_cost":"{2}{R}{R}","cmc":4.0,"type_line":"Sorcery","oracle_text":"Untap all creatures that attacked this turn. After this main phase, there is an additional combat phase followed by an additional main phase.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"dc1c0e8c-d0c1-445c-968f-7dec91e5d5fc","edhrec_rank":1598,"usd":"3.13","released_at":"2020-11-20","set":"cmr","rarity":"rare","reserved":false},
{"name":"Amulet of Vigor","mana_cost":"{1}","cmc":1.0,"type_line":"Artifact","oracle_text":"Whenever a permanent you control enters tapped, untap it.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"dba16032-66c1-4ccb-9d65-d41ac550d182","edhrec_rank":1252,"usd":"52.08","released_at":"2010-02-05","set":"wwk","rarity":"rare","reserved":false},
{"name":"Hokori, Dust Drinker","mana_cost":"{2}{W}{W}","cmc":4.0,"type_line":"Legendary Creature — Spirit","oracle_text":"Lands don't untap during their controllers' untap steps.\nAt the beginning of each player's upkeep, that player untaps a land they control.","power":"2","toughness":"2","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"d2aaf485-8c74-4a27-b80b-f600c20d8b9c","edhrec_rank":14040,"usd":"2.19","released_at":"2005-02-04","set":"bok","rarity":"rare","reserved":false},
{"name":"Disrupt Decorum","mana_cost":"{2}{R}{R}","cmc":4.0,"type_line":"Sorcery","oracle_text":"Goad all creatures you don't control. (Until your next turn, those creatures attack each combat if able and attack a player other than you if able.)","colors":["R"],"color_identity":["R"],"keywords":["Goad"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"9b084cd4-cc21-4f3a-9ac5-1e1160a31aa6","edhrec_rank":895,"usd":"0.92","released_at":"2026-11-13","set":"trc","rarity":"rare","reserved":false},
{"name":"Lure","mana_cost":"{1}{G}{G}","cmc":3.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nAll creatures able to block enchanted creature do so.","colors":["G"],"color_identity":["G"],"keywords":["Enchant"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"7a7425ba-4478-4bc4-855f-abf947ea4fa2","edhrec_rank":6906,"usd":"0.20","released_at":"2017-11-17","set":"ima","rarity":"uncommon","reserved":false},
{"name":"War's Toll","mana_cost":"{3}{R}","cmc":4.0,"type_line":"Enchantment","oracle_text":"Whenever an opponent taps a land for mana, tap all lands that player controls.\nIf a creature an opponent controls attacks, all creatures that opponent controls attack if able.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"ba4e4afb-24bb-47de-aba8-89d21b11d45c","edhrec_rank":5504,"usd":"9.25","released_at":"2018-06-08","set":"bbd","rarity":"rare","reserved":false},
{"name":"Juggernaut","mana_cost":"{4}","cmc":4.0,"type_line":"Artifact Creature — Juggernaut","oracle_text":"This creature attacks each combat if able.\nThis creature can't be blocked by Walls.","power":"5","toughness":"3","colors":[],"color_identity":[],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"4ac9116f-36bc-4d71-b696-d6ee064e1d58","edhrec_rank":18586,"usd":"0.08","released_at":"2024-11-15","set":"fdn","rarity":"uncommon","reserved":false},
{"name":"Avatar of Slaughter","mana_cost":"{6}{R}{R}","cmc":8.0,"type_line":"Creature — Avatar","oracle_text":"All creatures have double strike and attack each combat if able.","power":"8","toughness":"8","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"2fc6305e-e75e-478a-826b-49f655ed832c","edhrec_rank":7780,"usd":"0.34","released_at":"2023-08-04","set":"cmm","rarity":"rare","reserved":false},
{"name":"Basandra, Battle Seraph","mana_cost":"{3}{R}{W}","cmc":5.0,"type_line":"Legendary Creature — Angel","oracle_text":"Flying\nPlayers can't cast spells during combat.\n{R}: Target creature attacks this turn if able.","power":"4","toughness":"4","colors":["R","W"],"color_identity":["R","W"],"keywords":["Flying"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"4a480736-4cdc-4e3a-a8cb-d1c726982f9f","edhrec_rank":13249,"usd":"3.87","released_at":"2017-06-09","set":"cma","rarity":"rare","reserved":false},
{"name":"Infectious Bloodlust","mana_cost":"{1}{R}","cmc":2.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +2/+1, has haste, and attacks each combat if able.\nWhen enchanted creature dies, you may search your library for a card named Infectious Bloodlust, reveal it, put it into your hand, then shuffle.","colors":["R"],"color_identity":["R"],"keywords":["Enchant"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"9cd8ca01-e8a9-47ea-8899-b016a2dcaea8","edhrec_rank":30074,"usd":"0.05","released_at":"2015-07-17","set":"ori","rarity":"common","reserved":false},
{"name":"Goblin Spymaster","mana_cost":"{2}{R}","cmc":3.0,"type_line":"Creature — Goblin Rogue","oracle_text":"First strike\nAt the beginning of each opponent's end step, that player creates a 1/1 red Goblin creature token with \"Creatures you control attack each combat if able.\"","power":"2","toughness":"1","colors":["R"],"color_identity":["R"],"keywords":["First strike"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"ec08df88-3c13-4940-a090-0c502b9b12f1","edhrec_rank":5999,"usd":"2.64","released_at":"2022-06-10","set":"clb","rarity":"rare","reserved":false},
{"name":"Spatial Contortion","mana_cost":"{1}{C}","cmc":2.0,"type_line":"Instant","oracle_text":"({C} represents colorless mana.)\nTarget creature gets +3/-3 until end of turn.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"7346337e-ac12-4dd2-826d-77ec0013e74f","edhrec_rank":7794,"usd":"0.38","released_at":"2023-08-04","set":"cmm","rarity":"uncommon","reserved":false},
{"name":"Giant Growth","mana_cost":"{G}","cmc":1.0,"type_line":"Instant","oracle_text":"Target creature gets +3/+3 until end of turn.","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"5748ebf1-24e3-499d-ab7c-c2cebd462a24","edhrec_rank":3303,"usd":"0.14","released_at":"2026-06-26","set":"msh","rarity":"common","reserved":false},
{"name":"Obelisk Spider","mana_cost":"{1}{B}{G}","cmc":3.0,"type_line":"Creature — Spider","oracle_text":"Reach\nWhenever this creature deals combat damage to a creature, put a -1/-1 counter on that creature.\nWhenever you put one or more -1/-1 counters on a creature, each opponent loses 1 life and you gain 1 life.","power":"1","toughness":"4","colors":["B","G"],"color_identity":["B","G"],"keywords":["Reach"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"f7289e62-ce5e-4f11-8d64-9fb62531b578","edhrec_rank":4784,"usd":"1.92","released_at":"2017-07-14","set":"hou","rarity":"uncommon","reserved":false},
{"name":"Champion of the Weird","mana_cost":"{3}{B}","cmc":4.0,"type_line":"Creature — Goblin Berserker","oracle_text":"As an additional cost to cast this spell, behold a Goblin and exile it. (Exile a Goblin you control or a Goblin card from your hand.)\nPay 1 life, Blight 2: Target opponent blights 2. Activate only as a sorcery.\nWhen this creature leaves the battlefield, return the exiled card to its owner's hand.","power":"5","toughness":"5","colors":["B"],"color_identity":["B"],"keywords":["Blight","Behold"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"1726f9cd-6f18-4509-b95b-bca82ba795a4","edhrec_rank":13389,"usd":"0.26","released_at":"2026-01-23","set":"ecl","rarity":"rare","reserved":false},
{"name":"Black Sun's Zenith","mana_cost":"{X}{B}{B}","cmc":2.0,"type_line":"Sorcery","oracle_text":"Put X -1/-1 counters on each creature. Shuffle Black Sun's Zenith into its owner's library.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"038c0165-32b6-4e81-8180-604b49905207","edhrec_rank":1931,"usd":"0.34","released_at":"2026-01-23","set":"ecc","rarity":"rare","reserved":false},
{"name":"Flowstone Slide","mana_cost":"{X}{2}{R}{R}","cmc":4.0,"type_line":"Sorcery","oracle_text":"All creatures get +X/-X until end of turn.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"ad779760-1197-4248-8e21-7a048122640f","edhrec_rank":28553,"usd":"0.26","released_at":"2007-07-13","set":"10e","rarity":"rare","reserved":false},
{"name":"Overrun","mana_cost":"{2}{G}{G}{G}","cmc":5.0,"type_line":"Sorcery","oracle_text":"Creatures you control get +3/+3 and gain trample until end of turn. (Each of those creatures can deal excess combat damage to the player or planeswalker it's attacking.)","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"204f9afe-c20b-4933-b5cd-aa572784762a","edhrec_rank":1740,"usd":"0.32","released_at":"2024-11-15","set":"fdn","rarity":"uncommon","reserved":false},
{"name":"Retraced Image","mana_cost":"{U}","cmc":1.0,"type_line":"Sorcery","oracle_text":"Reveal a card in your hand, then put that card onto the battlefield if it has the same name as a permanent.","color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a97f2f2a-5a8c-4f8a-99d1-83ebc4b0bdba"},
{"name":"Gaea's Touch","mana_cost":"{G}{G}","cmc":2.0,"type_line":"Enchantment","oracle_text":"{0}: You may put a basic Forest card from your hand onto the battlefield. Activate only as a sorcery and only once each turn.\nSacrifice this enchantment: Add {G}{G}.","color_identity":["G"],"keywords":[],"produced_mana":["G"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"ddd053ea-5b91-4def-a003-2e297a170d99"},
{"name":"Pyxis of Pandemonium","mana_cost":"{1}","cmc":1.0,"type_line":"Artifact","oracle_text":"{T}: Each player exiles the top card of their library face down.\n{7}, {T}, Sacrifice this artifact: Each player turns face up all cards they own exiled with this artifact, then puts all permanent cards among them onto the battlefield.","color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"4b746fe1-4c11-4dfd-bdc9-edd394478861"},
{"name":"Trove Warden","mana_cost":"{2}{W}{W}","cmc":4.0,"type_line":"Creature — Cat Beast","oracle_text":"Vigilance\nLandfall — Whenever a land you control enters, exile target permanent card with mana value 3 or less from your graveyard.\nWhen this creature dies, put each permanent card exiled with it onto the battlefield under the control of that card's owner.","color_identity":["W"],"keywords":["Vigilance","Landfall"],"power":"3","toughness":"4","layout":"normal","legalities":{"commander":"legal"},"oracle_id":"9056eba4-612b-4e82-8689-fe098241b007"},
{"name":"Tiller Engine","mana_cost":"{2}","cmc":2.0,"type_line":"Artifact Creature — Construct","oracle_text":"Whenever a land you control enters tapped, choose one —\n• Untap that land.\n• Tap target nonland permanent an opponent controls.","color_identity":[],"keywords":[],"power":"1","toughness":"3","layout":"normal","legalities":{"commander":"legal"},"oracle_id":"62f6baba-da3b-45b8-a3c1-efb75763cca8"},
{"name":"Cerulean Wisps","mana_cost":"{U}","cmc":1.0,"type_line":"Instant","oracle_text":"Target creature becomes blue until end of turn. Untap that creature.\nDraw a card.","color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a6605c50-558e-417c-8c75-6c45b06d6e13"},
{"name":"Illusionist's Gambit","mana_cost":"{2}{U}{U}","cmc":4.0,"type_line":"Instant","oracle_text":"Cast this spell only during the declare blockers step on an opponent's turn.\nRemove all attacking creatures from combat and untap them. After this phase, there is an additional combat phase. Each of those creatures attacks that combat if able. They can't attack you or planeswalkers you control that combat.","color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"333745d9-e930-439b-94d6-3aeea2877f69"},
{"name":"Xantcha, Sleeper Agent","mana_cost":"{1}{B}{R}","cmc":3.0,"type_line":"Legendary Creature — Phyrexian Minion","oracle_text":"Xantcha enters under the control of an opponent of your choice.\nXantcha attacks each combat if able and can't attack its owner or planeswalkers its owner controls.\n{3}: Xantcha's controller loses 2 life and you draw a card. Any player may activate this ability.","color_identity":["B","R"],"keywords":[],"power":"5","toughness":"5","layout":"normal","legalities":{"commander":"legal"},"oracle_id":"0f0f3712-8d13-41a5-b332-2ab34e48d79d"},
{"name":"Die Young","mana_cost":"{1}{B}","cmc":2.0,"type_line":"Sorcery","oracle_text":"Choose target creature. You get {E}{E} (two energy counters), then you may pay any amount of {E}. The creature gets -1/-1 until end of turn for each {E} paid this way.","color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"4bcc54d1-8ab6-4ad3-91b6-97fb02b88cc0"},
{"name":"Path of Discovery","mana_cost":"{3}{G}","cmc":4.0,"type_line":"Enchantment","oracle_text":"Whenever a creature you control enters, it explores. (Reveal the top card of your library. Put that card into your hand if it's a land. Otherwise, put a +1/+1 counter on the creature, then put the card back or put it into your graveyard.)","color_identity":["G"],"keywords":["Explore"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"52714c3c-6821-44dd-88ba-813554df9914"},
{"name":"Merfolk Branchwalker","mana_cost":"{1}{G}","cmc":2.0,"type_line":"Creature — Merfolk Scout","oracle_text":"When this creature enters, it explores. (Reveal the top card of your library. Put that card into your hand if it's a land. Otherwise, put a +1/+1 counter on this creature, then put the card back or put it into your graveyard.)","color_identity":["G"],"keywords":["Explore"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"24b5dbe3-578a-4897-8215-e723f00a8f1a"},
{"name":"Blind Obedience","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Enchantment","oracle_text":"Extort (Whenever you cast a spell, you may pay {W/B}. If you do, each opponent loses 1 life and you gain that much life.)\nArtifacts and creatures your opponents control enter tapped.","colors":["W"],"color_identity":["W"],"keywords":["Extort"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"5d998c09-7d89-4265-ada4-6d80cbf56dae"},
{"name":"Syndic of Tithes","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Creature — Human Cleric","oracle_text":"Extort (Whenever you cast a spell, you may pay {W/B}. If you do, each opponent loses 1 life and you gain that much life.)","power":"2","toughness":"2","colors":["W"],"color_identity":["W"],"keywords":["Extort"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8f5c52d2-0583-4c94-a043-15b2118877fa"},
{"name":"Charging Cinderhorn","mana_cost":"{3}{R}","cmc":4.0,"type_line":"Creature — Elemental Ox","oracle_text":"Haste\nAt the beginning of each player's end step, if no creatures attacked this turn, put a fury counter on this creature. Then this creature deals damage equal to the number of fury counters on it to that player.","power":"4","toughness":"2","colors":["R"],"color_identity":["R"],"keywords":["Haste"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"397e0d30-a3bf-4b33-98b6-b880f8de5cbb"},
{"name":"Self-Destruct","mana_cost":"{1}{R}","cmc":2.0,"type_line":"Instant","oracle_text":"Target creature you control deals X damage to any other target and X damage to itself, where X is its power.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"98bf6311-bc9b-4bf8-ac83-c041973b86d0"},
{"name":"Airbending Lesson","mana_cost":"{2}{W}","cmc":3.0,"type_line":"Instant — Lesson","oracle_text":"Airbend target nonland permanent. (Exile it. While it's exiled, its owner may cast it for {2} rather than its mana cost.)\nDraw a card.","colors":["W"],"color_identity":["W"],"keywords":["Airbend"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"e101b744-9175-4aa5-bf80-d6944359e538"},
{"name":"Appa, Loyal Sky Bison","mana_cost":"{4}{W}{W}","cmc":6.0,"type_line":"Legendary Creature — Bison Ally","oracle_text":"Flying\nWhenever Appa enters or attacks, choose one —\n• Target creature you control gains flying until end of turn.\n• Airbend another target nonland permanent you control. (Exile it. While it's exiled, its owner may cast it for {2} rather than its mana cost.)","power":"4","toughness":"4","colors":["W"],"color_identity":["W"],"keywords":["Flying","Airbend"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"c6e28cf0-81c7-4f52-a29b-988cc6fd31ee"},
{"name":"Barter in Blood","mana_cost":"{2}{B}{B}","cmc":4.0,"type_line":"Sorcery","oracle_text":"Each player sacrifices two creatures of their choice.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"9167998d-5cac-47d7-99f2-f38122f7b8e7"},
{"name":"Circle of Protection: Shadow","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Enchantment","oracle_text":"{1}: The next time a creature of your choice with shadow would deal damage to you this turn, prevent that damage.","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"07c42f46-800e-4d2a-b844-c125ab93190d"},
{"name":"Mercenaries","mana_cost":"{3}{W}","cmc":4.0,"type_line":"Creature — Human Mercenary","oracle_text":"{3}: The next time this creature would deal damage to you this turn, prevent that damage. Any player may activate this ability.","power":"3","toughness":"3","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"9d96671c-7a98-48ec-b479-bc451e18264d"},
{"name":"Thalia, Heretic Cathar","mana_cost":"{2}{W}","cmc":3.0,"type_line":"Legendary Creature — Human Soldier","oracle_text":"First strike\nCreatures and nonbasic lands your opponents control enter tapped.","power":"3","toughness":"2","colors":["W"],"color_identity":["W"],"keywords":["First strike"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"13be47e4-9da2-4f9e-baf0-db96f7777ccb"},
{"name":"Due Respect","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Instant","oracle_text":"Permanents enter tapped this turn.\nDraw a card.","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"1c367fa2-844a-4083-9484-c6def1dee8a8"},
{"name":"Crawlspace","mana_cost":"{3}","cmc":3.0,"type_line":"Artifact","oracle_text":"No more than two creatures can attack you each combat.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"2296370c-fe34-4df6-92a5-260f1634bede"},
{"name":"The Eternal Wanderer","mana_cost":"{4}{W}{W}","cmc":6.0,"type_line":"Legendary Planeswalker","oracle_text":"No more than one creature can attack The Eternal Wanderer each combat.\n+1: Exile up to one target artifact or creature. Return that card to the battlefield under its owner's control at the beginning of that player's next end step.\n0: Create a 2/2 white Samurai creature token with double strike.\n−4: For each player, choose a creature that player controls. Each player sacrifices all creatures they control not chosen this way.","loyalty":"5","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"20a1671d-e8a4-4cf1-87a7-f2f6319f4b9e"},
{"name":"Meekstone","mana_cost":"{1}","cmc":1.0,"type_line":"Artifact","oracle_text":"Creatures with power 3 or greater don't untap during their controllers' untap steps.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"5ba73182-30a7-4bad-9cb6-c0feecc2db33"},
{"name":"Frost Breath","mana_cost":"{2}{U}","cmc":3.0,"type_line":"Instant","oracle_text":"Tap up to two target creatures. Those creatures don't untap during their controller's next untap step.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"382097b3-f753-493c-bde4-101c0538feb4"},
{"name":"Linvala, Keeper of Silence","mana_cost":"{2}{W}{W}","cmc":4.0,"type_line":"Legendary Creature — Angel","oracle_text":"Flying\nActivated abilities of creatures your opponents control can't be activated.","power":"3","toughness":"4","colors":["W"],"color_identity":["W"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"88dadc31-dfac-41b3-bf2a-65fa89e3c16d"},
{"name":"Teferi, Mage of Zhalfir","mana_cost":"{2}{U}{U}{U}","cmc":5.0,"type_line":"Legendary Creature — Human Wizard","oracle_text":"Flash\nCreature cards you own that aren't on the battlefield have flash.\nEach opponent can cast spells only any time they could cast a sorcery.","power":"3","toughness":"4","colors":["U"],"color_identity":["U"],"keywords":["Flash"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"2b6cbd55-5adc-4a34-ac45-8531705a7ee1"},
{"name":"Ugin's Nexus","mana_cost":"{5}","cmc":5.0,"type_line":"Legendary Artifact","oracle_text":"If a player would begin an extra turn, that player skips that turn instead.\nIf Ugin's Nexus would be put into a graveyard from the battlefield, instead exile it and take an extra turn after this one.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"fe2afa18-54d0-4595-af27-256398793a42"},
{"name":"Bilbo, Thief in the Night","mana_cost":"{1}{U}","cmc":2.0,"type_line":"Legendary Creature — Halfling Rogue","oracle_text":"Spells you cast from anywhere other than your hand cost {1} less to cast.\nWhenever Bilbo attacks, you may cast an artifact, instant, or sorcery spell from your graveyard. If an instant or sorcery spell cast this way would be put into your graveyard, exile it instead.","power":"2","toughness":"2","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"72a9a85d-7cfc-4b3c-82db-9d35be6c0982"},
{"name":"Gravecrawler","mana_cost":"{B}","cmc":1.0,"type_line":"Creature — Zombie","oracle_text":"This creature can't block.\nYou may cast this card from your graveyard as long as you control a Zombie.","power":"2","toughness":"1","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"09ff28b1-b6c9-48e6-b12e-2f0e644f709f"},
{"name":"Mizzix's Mastery","mana_cost":"{3}{R}","cmc":4.0,"type_line":"Sorcery","oracle_text":"Exile target card that's an instant or sorcery from your graveyard. For each card exiled this way, copy it, and you may cast the copy without paying its mana cost. Exile Mizzix's Mastery.\nOverload {5}{R}{R}{R} (You may cast this spell for its overload cost. If you do, change \"target\" in its text to \"each.\")","colors":["R"],"color_identity":["R"],"keywords":["Overload"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"40362fe0-a1a9-4d76-8c35-eac474b91af5"},
{"name":"Gorex, the Tombshell","mana_cost":"{6}{B}{B}","cmc":8.0,"type_line":"Legendary Creature — Zombie Turtle","oracle_text":"As an additional cost to cast this spell, you may exile any number of creature cards from your graveyard. This spell costs {2} less to cast for each card exiled this way.\nDeathtouch\nWhenever Gorex attacks or dies, choose a card at random exiled with Gorex and put that card into its owner's hand.","power":"4","toughness":"4","colors":["B"],"color_identity":["B"],"keywords":["Deathtouch"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"04238d49-941e-4298-8ef6-8e8e723f4034"},
{"name":"Enduring Renewal","mana_cost":"{2}{W}{W}","cmc":4.0,"type_line":"Enchantment","oracle_text":"Play with your hand revealed.\nIf you would draw a card, reveal the top card of your library instead. If it's a creature card, put it into your graveyard. Otherwise, draw a card.\nWhenever a creature is put into your graveyard from the battlefield, return it to your hand.","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"47a080c4-ff04-4f52-aca0-2b8e4f4d931e"},
{"name":"Rancor","mana_cost":"{G}","cmc":1.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +2/+0 and has trample.\nWhen this Aura is put into a graveyard from the battlefield, return it to its owner's hand.","colors":["G"],"color_identity":["G"],"keywords":["Enchant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"9d2d6479-531c-4ce1-b52b-00e36fa63b64"},
{"name":"Kozilek, Butcher of Truth","mana_cost":"{10}","cmc":10.0,"type_line":"Legendary Creature — Eldrazi","oracle_text":"When you cast this spell, draw four cards.\nAnnihilator 4 (Whenever this creature attacks, defending player sacrifices four permanents of their choice.)\nWhen Kozilek is put into a graveyard from anywhere, its owner shuffles their graveyard into their library.","power":"12","toughness":"12","colors":[],"color_identity":[],"keywords":["Annihilator"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"7b8528b0-71eb-4c9e-bed9-aa2d2e84038f"},
{"name":"Nim Deathmantle","mana_cost":"{2}","cmc":2.0,"type_line":"Artifact — Equipment","oracle_text":"Equipped creature gets +2/+2, has intimidate, and is a black Zombie. (A creature with intimidate can't be blocked except by artifact creatures and/or creatures that share a color with it.)\nWhenever a nontoken creature is put into your graveyard from the battlefield, you may pay {4}. If you do, return that card to the battlefield and attach this Equipment to it.\nEquip {4}","colors":[],"color_identity":[],"keywords":["Equip"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"66d41377-626d-4ae6-ba86-17bf0c8b3362"},
{"name":"Reassembling Skeleton","mana_cost":"{1}{B}","cmc":2.0,"type_line":"Creature — Skeleton Warrior","oracle_text":"{1}{B}: Return this card from your graveyard to the battlefield tapped.","power":"1","toughness":"1","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"9dbc3530-b278-4c8d-b2cc-a09dfac9d5e5"},
{"name":"Afterlife from the Loam","mana_cost":"{5}{B}{B}{B}","cmc":8.0,"type_line":"Sorcery","oracle_text":"Delve (Each card you exile from your graveyard while casting this spell pays for {1}.)\nFor each player, choose up to one target creature card in that player's graveyard. Put those cards onto the battlefield under your control. They're Zombies in addition to their other types.","colors":["B"],"color_identity":["B"],"keywords":["Delve"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"151c867f-cc77-42de-9ae5-5fd2233ccdab"},
{"name":"Victimize","mana_cost":"{2}{B}","cmc":3.0,"type_line":"Sorcery","oracle_text":"Choose two target creature cards in your graveyard. Sacrifice a creature. If you do, return the chosen cards to the battlefield tapped.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"240e85d3-e495-4877-8609-4b4056c402f7"},
{"name":"Gerrard's Hourglass Pendant","mana_cost":"{1}","cmc":1.0,"type_line":"Legendary Artifact","oracle_text":"Flash\nIf a player would begin an extra turn, that player skips that turn instead.\n{4}, {T}, Exile Gerrard's Hourglass Pendant: Return to the battlefield tapped all artifact, creature, enchantment, and land cards in your graveyard that were put there from the battlefield this turn.","colors":[],"color_identity":[],"keywords":["Flash"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"01591d42-4ef8-471d-beda-d31186bba6a6"},
{"name":"Faith's Reward","mana_cost":"{3}{W}","cmc":4.0,"type_line":"Instant","oracle_text":"Return to the battlefield all permanent cards in your graveyard that were put there from the battlefield this turn.","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"2fbb6703-3517-4117-9ca4-45e90a6216ce"},
{"name":"Champion of Lambholt","mana_cost":"{1}{G}{G}","cmc":3.0,"type_line":"Creature — Human Warrior","oracle_text":"Creatures with power less than this creature's power can't block creatures you control.\nWhenever another creature you control enters, put a +1/+1 counter on this creature.","power":"1","toughness":"1","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"c549b0fd-1e08-4873-952e-a14dc45a0fd2"},
{"name":"Spectral Grasp","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature can't attack you or planeswalkers you control.\nEnchanted creature can't block creatures you control.","colors":["W"],"color_identity":["W"],"keywords":["Enchant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"4d2377fb-ac3b-453b-b632-abe918d72529"},
{"name":"Dryad of the Ilysian Grove","mana_cost":"{2}{G}","cmc":3.0,"type_line":"Enchantment Creature — Nymph Dryad","oracle_text":"You may play an additional land on each of your turns.\nLands you control are every basic land type in addition to their other types.","power":"2","toughness":"4","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"bdbde5d0-f5e4-44da-b27c-b4ad6f374cc9"},
{"name":"Realmwright","mana_cost":"{U}","cmc":1.0,"type_line":"Creature — Vedalken Wizard","oracle_text":"As this creature enters, choose a basic land type.\nLands you control are the chosen type in addition to their other types.","power":"1","toughness":"1","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"bad869dd-e844-46ca-be53-73c4bc19d09c"},
{"name":"Chromatic Orrery","mana_cost":"{7}","cmc":7.0,"type_line":"Legendary Artifact","oracle_text":"You may spend mana as though it were mana of any color.\n{T}: Add {C}{C}{C}{C}{C}.\n{5}, {T}: Draw a card for each color among permanents you control.","colors":[],"color_identity":[],"keywords":[],"produced_mana":["C"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"95c3976c-33f3-490b-bfd3-7f1af2fe0416"},
{"name":"Hostage Taker","mana_cost":"{2}{U}{B}","cmc":4.0,"type_line":"Creature — Human Pirate","oracle_text":"When this creature enters, exile another target creature or artifact until this creature leaves the battlefield. You may cast that card for as long as it remains exiled, and mana of any type can be spent to cast that spell.","power":"2","toughness":"3","colors":["B","U"],"color_identity":["B","U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"c5c2d209-e3ef-4b0d-85f5-e7402dcf09eb"},
{"name":"Coiling Oracle","mana_cost":"{G}{U}","cmc":2.0,"type_line":"Creature — Snake Elf Druid","oracle_text":"When this creature enters, reveal the top card of your library. If it's a land card, put it onto the battlefield. Otherwise, put that card into your hand.","power":"1","toughness":"1","colors":["G","U"],"color_identity":["G","U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"69fd4ddf-9ed8-4c56-bef3-9944daf05e4f"},
{"name":"Zuko, Firebending Master","mana_cost":"{1}{R}","cmc":2.0,"type_line":"Legendary Creature — Human Noble Ally","oracle_text":"First strike\nFirebending X, where X is the number of experience counters you have. (Whenever this creature attacks, add X {R}. This mana lasts until end of combat.)\nWhenever you cast a spell during combat, you get an experience counter.","power":"2","toughness":"2","colors":["R"],"color_identity":["R"],"keywords":["First strike","Firebending"],"produced_mana":["R"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"33db6dc8-2c88-4a7f-8d4d-3bc9fb6544b2"},
{"name":"Boiling Rock Rioter","mana_cost":"{2}{B}","cmc":3.0,"type_line":"Creature — Human Rogue Ally","oracle_text":"Firebending 1 (Whenever this creature attacks, add {R}. This mana lasts until end of combat.)\nTap an untapped Ally you control: Exile target card from a graveyard.\nWhenever this creature attacks, you may cast an Ally spell from among cards you own exiled with this creature.","power":"3","toughness":"3","colors":["B"],"color_identity":["B"],"keywords":["Firebending"],"produced_mana":["R"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"5193172c-9024-409e-bd9e-0387971d65fe"},
{"name":"Krumar Initiate","mana_cost":"{1}{B}","cmc":2.0,"type_line":"Creature — Human Cleric","oracle_text":"{X}{B}, {T}, Pay X life: This creature endures X. Activate only as a sorcery. (Put X +1/+1 counters on it or create an X/X white Spirit creature token.)","power":"2","toughness":"2","colors":["B"],"color_identity":["B"],"keywords":["Endure"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"65a7fb13-77b9-44ea-9e0e-34daef82eb69"},
{"name":"Renata, Called to the Hunt","mana_cost":"{2}{G}{G}","cmc":4.0,"type_line":"Legendary Enchantment Creature — Demigod","oracle_text":"Renata's power is equal to your devotion to green. (Each {G} in the mana costs of permanents you control counts toward your devotion to green.)\nEach other creature you control enters with an additional +1/+1 counter on it.","power":"*","toughness":"3","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"6761b077-7a89-42c9-93ab-675fe4231564"},
{"name":"Abzan Falconer","mana_cost":"{2}{W}","cmc":3.0,"type_line":"Creature — Human Soldier","oracle_text":"Outlast {W} ({W}, {T}: Put a +1/+1 counter on this creature. Outlast only as a sorcery.)\nEach creature you control with a +1/+1 counter on it has flying.","power":"2","toughness":"3","colors":["W"],"color_identity":["W"],"keywords":["Outlast"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8b972819-507a-40a9-ab1f-1a674ea56083"},
{"name":"Kindred Boon","mana_cost":"{2}{W}{W}","cmc":4.0,"type_line":"Enchantment","oracle_text":"As this enchantment enters, choose a creature type.\n{1}{W}: Put a divinity counter on target creature you control of the chosen type.\nEach creature you control with a divinity counter on it has indestructible.","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f04441b0-755c-4e7b-a9e4-4e03b8175ab6"},
{"name":"Thrill of Possibility","mana_cost":"{1}{R}","cmc":2.0,"type_line":"Instant","oracle_text":"As an additional cost to cast this spell, discard a card.\nDraw two cards.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"1cb0610b-a731-42c2-b93f-0a29f63cebf4"},
{"name":"Lightning Axe","mana_cost":"{R}","cmc":1.0,"type_line":"Instant","oracle_text":"As an additional cost to cast this spell, discard a card or pay {5}.\nLightning Axe deals 5 damage to target creature.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"81b90905-fbc0-426a-a084-c3300533abb4"},
{"name":"Verdant Rebirth","mana_cost":"{1}{G}","cmc":2.0,"type_line":"Instant","oracle_text":"Until end of turn, target creature gains \"When this creature dies, return it to its owner's hand.\"\nDraw a card.","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"c35540ad-9ab1-4be9-b97d-603813394a26"},
{"name":"Undying Malice","mana_cost":"{B}","cmc":1.0,"type_line":"Instant","oracle_text":"Until end of turn, target creature gains \"When this creature dies, return it to the battlefield tapped under its owner's control with a +1/+1 counter on it.\"","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8b061702-1bc3-45aa-a758-446b25034801"},
{"name":"Breathkeeper Seraph","mana_cost":"{4}{W}{W}","cmc":6.0,"type_line":"Creature — Angel","oracle_text":"Flying, soulbond (You may pair this creature with another unpaired creature when either enters. They remain paired for as long as you control both of them.)\nAs long as Breathkeeper Seraph is paired with another creature, each of those creatures has \"When this creature dies, you may return it to the battlefield under its owner's control at the beginning of your next upkeep.\"","colors":["W"],"color_identity":["W"],"keywords":["Flying","Soulbond"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a41e632f-9d36-44d2-b1dd-e17df0d2486e"},
{"name":"Skyward Eye Prophets","mana_cost":"{3}{G}{W}{U}","cmc":6.0,"type_line":"Creature — Human Wizard","oracle_text":"Vigilance\n{T}: Reveal the top card of your library. If it's a land card, put it onto the battlefield. Otherwise, put it into your hand.","colors":["G","U","W"],"color_identity":["G","U","W"],"keywords":["Vigilance"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"45bef776-121b-4489-9c46-f7b4fd4c3c0d"},
{"name":"Fatal Grudge","mana_cost":"{B}{R}","cmc":2.0,"type_line":"Sorcery","oracle_text":"As an additional cost to cast this spell, sacrifice a nonland permanent.\nEach opponent chooses a permanent they control that shares a card type with the sacrificed permanent and sacrifices it.\nDraw a card.","colors":["B","R"],"color_identity":["B","R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"37114872-9804-4ee8-a443-21ea6eaddb0c"},
{"name":"Tariff","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Sorcery","oracle_text":"Each player sacrifices the creature they control with the greatest mana value unless they pay that creature's mana cost. If two or more creatures a player controls are tied for greatest, that player chooses one.","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"e96b0560-1d91-48df-b42f-3b7d9c6d94bd"},
{"name":"Samite Blessing","mana_cost":"{W}","cmc":1.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature has \"{T}: The next time a source of your choice would deal damage to target creature this turn, prevent that damage.\"","colors":["W"],"color_identity":["W"],"keywords":["Enchant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a524ae69-2594-467d-af0a-27b9984d4300"},
{"name":"Reverse Damage","mana_cost":"{1}{W}{W}","cmc":3.0,"type_line":"Instant","oracle_text":"The next time a source of your choice would deal damage to you this turn, prevent that damage. You gain life equal to the damage prevented this way.","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"eaaf7c30-f463-4115-a40e-7dc717063413"},
{"name":"Stasis","mana_cost":"{1}{U}","cmc":2.0,"type_line":"Enchantment","oracle_text":"Players skip their untap steps.\nAt the beginning of your upkeep, sacrifice this enchantment unless you pay {U}.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a8cf1379-0195-4e11-b994-481ef1284245"},
{"name":"Brine Elemental","mana_cost":"{4}{U}{U}","cmc":6.0,"type_line":"Creature — Elemental","oracle_text":"Morph {5}{U}{U} (You may cast this card face down as a 2/2 creature for {3}. Turn it face up any time for its morph cost.)\nWhen this creature is turned face up, each opponent skips their next untap step.","colors":["U"],"color_identity":["U"],"keywords":["Morph"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"0e7b02fd-f2a3-493c-939b-ff9bca337774"},
{"name":"Custodi Squire","mana_cost":"{4}{W}","cmc":5.0,"type_line":"Creature — Spirit Cleric","oracle_text":"Flying\nWill of the council — When this creature enters, starting with you, each player votes for an artifact, creature, or enchantment card in your graveyard. Return each card with the most votes or tied for most votes to your hand.","colors":["W"],"color_identity":["W"],"keywords":["Flying","Will of the council"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"07c7193e-f591-4aee-a3cc-3a2c52a38f9b"},
{"name":"Scrounge","mana_cost":"{2}{B}","cmc":3.0,"type_line":"Sorcery","oracle_text":"Target opponent chooses an artifact card in their graveyard. Put that card onto the battlefield under your control.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"e6f0d7a9-41bd-4297-a07a-b81554a30262"},
{"name":"Curse of Exhaustion","mana_cost":"{2}{W}{W}","cmc":4.0,"type_line":"Enchantment — Aura Curse","oracle_text":"Enchant player\nEnchanted player can't cast more than one spell each turn.","colors":["W"],"color_identity":["W"],"keywords":["Enchant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"6659fae5-09d9-4095-8de3-643afd6ad3be"},
{"name":"Mortuary","mana_cost":"{3}{B}","cmc":4.0,"type_line":"Enchantment","oracle_text":"Whenever a creature is put into your graveyard from the battlefield, put that card on top of your library.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8bd2af55-5a48-4300-a893-ae6cd548db24"},
{"name":"Duskmantle Seer","mana_cost":"{2}{U}{B}","cmc":4.0,"type_line":"Creature — Vampire Wizard","oracle_text":"Flying\nAt the beginning of your upkeep, each player reveals the top card of their library, loses life equal to that card's mana value, then puts it into their hand.","colors":["B","U"],"color_identity":["B","U"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d8d9c7e2-8ae7-4e1c-9859-bb3b85a48117","power":"4","toughness":"4"},
{"name":"Kalitas, Traitor of Ghet","mana_cost":"{2}{B}{B}","cmc":4.0,"type_line":"Legendary Creature — Vampire Warrior","oracle_text":"Lifelink\nIf a nontoken creature an opponent controls would die, instead exile that card and create a 2/2 black Zombie creature token.\n{2}{B}, Sacrifice another Vampire or Zombie: Put two +1/+1 counters on Kalitas.","power":"3","toughness":"4","color_identity":["B"],"keywords":["Lifelink"],"layout":"normal","oracle_id":"e1cfd1cb-44a5-429f-a5c1-e6d29bad1c71","legalities":{"commander":"legal"}},
{"name":"Anger of the Gods","mana_cost":"{1}{R}{R}","cmc":3.0,"type_line":"Sorcery","oracle_text":"Anger of the Gods deals 3 damage to each creature. If a creature dealt damage this way would die this turn, exile it instead.","color_identity":["R"],"keywords":[],"layout":"normal","oracle_id":"3a7fe095-8278-4b1d-bec4-19b35bdcdd1b","legalities":{"commander":"legal"}},
{"name":"Containment Priest","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Creature — Human Cleric","oracle_text":"Flash\nIf a nontoken creature would enter and it wasn't cast, exile it instead.","power":"2","toughness":"2","color_identity":["W"],"keywords":["Flash"],"layout":"normal","oracle_id":"8a76a9b9-3127-45fe-b20f-a8f643276281","legalities":{"commander":"legal"}},
{"name":"Hallowed Moonlight","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Instant","oracle_text":"Until end of turn, if a creature would enter and it wasn't cast, exile it instead.\nDraw a card.","color_identity":["W"],"keywords":[],"layout":"normal","oracle_id":"e9541db2-2874-4307-b896-c403f6d82e68","legalities":{"commander":"legal"}},
{"name":"Barl's Cage","mana_cost":"{4}","cmc":4.0,"type_line":"Artifact","oracle_text":"{3}: Target creature doesn't untap during its controller's next untap step.","color_identity":[],"keywords":[],"layout":"normal","oracle_id":"eb260cd3-9060-4a5e-bc60-a8ca13d542cc","legalities":{"commander":"legal"}},
{"name":"Sleeper Dart","mana_cost":"{2}","cmc":2.0,"type_line":"Artifact","oracle_text":"When this artifact enters, draw a card.\n{T}, Sacrifice this artifact: Target creature doesn't untap during its controller's next untap step.","color_identity":[],"keywords":[],"layout":"normal","oracle_id":"1f1b6130-3f18-4989-922b-438e41d683da","legalities":{"commander":"legal"}}
]}"###;
fn extra_index() -> Index {
    // Tests share a process, so each call needs its own directory.
    static N: AtomicUsize = AtomicUsize::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("roles-extra-oracle-{}-{n}", std::process::id()));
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
        ("mill-double", "Bruvac the Grandiloquent", "Rest in Peace"),
        ("mill-dredge", "Golgari Grave-Troll", "Dredge the Mire"),
        ("mill-rad", "Nuclear Fallout", "Radstorm"),
        ("mill-reveal", "Mind Grind", "Dark Confidant"),
        ("fill-search", "Entomb", "Demonic Tutor"),
        ("fill-look", "Grisly Salvage", "Impulse"),
        ("fill-outlet", "Chainer, Nightmare Adept", "Thirst for Knowledge"),
        ("fill-manifest", "Abhorrent Oculus", "Write into Being"),
        ("gain-control", "Hellkite Tyrant", "Harmless Offering"),
        ("control-aura", "Control Magic", "Pacifism"),
        ("exchange-control", "Gilded Drake", "Homeward Path"),
        ("theft-library", "Bribery", "Gonti, Lord of Luxury"),
        ("cheat-library", "Bribery", "Gonti, Lord of Luxury"),
        ("cheat-hand", "Stoneforge Mystic", "Burgeoning"),
        ("cheat-search", "Green Sun's Zenith", "Cultivate"),
        ("cheat-until", "Kindred Summons", "Hermit Druid"),
        ("cheat-top", "Chaos Warp", "Courser of Kruphix"),
        ("cheat-stored", "Pyxis of Pandemonium", "Trove Warden"),
        ("cheat-chosen", "Retraced Image", "Gaea's Touch"),
        ("cheat-ramp", "Kodama of the East Tree", "Sneak Attack"),
        ("discover", "Trumpeting Carnosaur", "Llanowar Elves"),
        ("turn-cast-lock", "Silence", "Grand Abolisher"),
        ("turn-attack-lock", "Festival", "Propaganda"),
        ("wheel-discard", "Windfall", "Faithless Looting"),
        ("wheel-shuffle", "Echo of Eons", "Elixir of Immortality"),
        ("wheel-exile", "Memory Jar", "Light Up the Stage"),
        ("wheel-draw-discard", "Tolarian Winds", "Faithless Looting"),
        ("wheel-draw-shuffle", "Winds of Change", "Elixir of Immortality"),
        ("untap-target", "Maze of Ith", "Claustrophobia"),
        ("untap-all", "Seedborn Muse", "Winter Orb"),
        ("untap-count", "Frantic Search", "Winter Orb"),
        ("untap-attached", "Freed from the Real", "Pacifism"),
        ("untap-pronoun", "Seedcradle Witch", "Act of Treason"),
        ("untap-team", "Valley Floodcaller", "Relentless Assault"),
        ("untap-trigger", "Amulet of Vigor", "Hokori, Dust Drinker"),
        ("untap-mode", "Tiller Engine", "Cerulean Wisps"),
        ("goad", "Disrupt Decorum", "Lure"),
        ("force-group", "War's Toll", "Juggernaut"),
        ("force-all", "Avatar of Slaughter", "Juggernaut"),
        ("force-one", "Basandra, Battle Seraph", "Infectious Bloodlust"),
        ("force-given", "Goblin Spymaster", "Juggernaut"),
        ("force-away", "Illusionist's Gambit", "Xantcha, Sleeper Agent"),
        ("pump-shrink", "Spatial Contortion", "Giant Growth"),
        ("minus-shrink", "Obelisk Spider", "Plague Belcher"),
        ("chosen-shrink", "Die Young", "Giant Growth"),
        ("minus-put", "Champion of the Weird", "Plague Belcher"),
        ("mass-minus-counters", "Black Sun's Zenith", "Plague Belcher"),
        ("mass-pump-shrink", "Flowstone Slide", "Overrun"),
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
        ("explore", "Path of Discovery", "Merfolk Branchwalker"),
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
        ("extort-drain", "Blind Obedience", "Lightning Bolt"),
        ("extort-lifegain", "Syndic of Tithes", "Lightning Bolt"),
        ("drain-damage-equal", "Charging Cinderhorn", "Gravitic Punch"),
        ("bite-x", "Self-Destruct", "Gravitic Punch"),
        ("airbend", "Airbending Lesson", "Appa, Loyal Sky Bison"),
        ("edict-mass", "Barter in Blood", "Diabolic Edict"),
        ("prevention-shield", "Circle of Protection: Shadow", "Mercenaries"),
        ("tapped-entry", "Thalia, Heretic Cathar", "Due Respect"),
        ("attack-cap", "Crawlspace", "The Eternal Wanderer"),
        ("untap-lock", "Meekstone", "Frost Breath"),
        ("ability-lock", "Linvala, Keeper of Silence", "Arrest"),
        ("sorcery-speed", "Teferi, Mage of Zhalfir", "Silence"),
        ("extra-turn-skip", "Ugin's Nexus", "Time Warp"),
        ("graveyard-cast", "Bilbo, Thief in the Night", "Gravecrawler"),
        ("graveyard-exile-cast", "Mizzix's Mastery", "Gorex, the Tombshell"),
        ("dies-to-hand", "Enduring Renewal", "Rancor"),
        ("graveyard-shuffle", "Elixir of Immortality", "Kozilek, Butcher of Truth"),
        ("dies-return", "Nim Deathmantle", "Reassembling Skeleton"),
        ("chosen-reanimate", "Afterlife from the Loam", "Eternal Witness"),
        ("return-all-cards", "Gerrard's Hourglass Pendant", "Faith's Reward"),
        ("cant-block-yours", "Champion of Lambholt", "Spectral Grasp"),
        ("every-land-type", "Dryad of the Ilysian Grove", "Realmwright"),
        ("spend-any", "Chromatic Orrery", "Hostage Taker"),
        ("top-land", "Coiling Oracle", "Courser of Kruphix"),
        ("firebending", "Zuko, Firebending Master", "Boiling Rock Rioter"),
        ("endure", "Krumar Initiate", "Arbor Armament"),
        ("counter-entry", "Renata, Called to the Hunt", "Spark Double"),
        ("counter-subset-grant", "Abzan Falconer", "Kindred Boon"),
        ("spell-rummage", "Thrill of Possibility", "Lightning Axe"),
        ("granted-to-hand", "Verdant Rebirth", "Undying Malice"),
        ("graveyard-chosen", "Custodi Squire", "Scrounge"),
        ("granted-return", "Breathkeeper Seraph", "Verdant Rebirth"),
        ("top-card-netted", "Skyward Eye Prophets", "Coiling Oracle"),
        ("edict-clause", "Fatal Grudge", "Tariff"),
        ("target-shield", "Samite Blessing", "Reverse Damage"),
        ("step-skip", "Stasis", "Brine Elemental"),
        ("aura-lock", "Curse of Exhaustion", "Pacifism"),
        ("death-exile", "Kalitas, Traitor of Ghet", "Anger of the Gods"),
        ("entry-lock", "Containment Priest", "Hallowed Moonlight"),
        ("freeze-lock", "Barl's Cage", "Sleeper Dart"),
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
        ("Abduction", "theft"), // 2026-12-22: taking control is theft, not removal.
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
        ("Pyretic Charge", &["anthem", "draw", "wheel"]),
        ("Staff of Titania", &["ramp", "tokens"]),
        ("Curse of Vengeance", &["draw", "lifegain"]),
        ("Marchesa's Emissary", &["counters"]),
        ("Heralds of Tzeentch", &["draw"]),
        ("Scavenger Regent // Exude Toxin", &["wipe"]),
        ("Windfall", &["draw", "wheel"]),
        ("Baleful Beholder", &["anthem", "evasion", "removal"]),
        ("Isolation at Orthanc", &["removal"]),
        ("He Who Hungers", &["discard", "recursion", "sac-outlet"]),
        ("Riding the Dilu Horse", &["evasion"]),
        ("Baylen, the Haymaker", &["counters", "draw", "fixing", "ramp"]),
        // Ruling 1 (2026-12-23): it returns only itself.
        ("Gigapede", &[]),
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
        ("Argothian Elder", &["ramp", "untap"]),
        ("Collective Inferno", &["finisher"]),
        ("Naga Vitalist", &["fixing", "ramp"]),
        ("Vedalken Infuser", &["counters"]),
        ("Deathgazer", &["removal"]),
        // Ruling 1 (2026-12-23): it returns only itself.
        ("Summoned Dromedary", &[]),
        ("Become the Pilot", &["evasion", "theft"]),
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
        ("Render Silent", "stax", false), // 2026-12-22: a one-turn lock riding on a counter gives no role.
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
    let mut ids = BTreeSet::new();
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
        // Ruling 20 (2026-12-23): the card only puts itself back into the library.
        ("Guan Yu, Sainted Warrior", &[]),
        ("Summon: Knights of Round", &["anthem", "counters", "protection", "tokens"]),
        ("Aeronaut Admiral", &["anthem", "evasion"]),
        ("It That Betrays", &["reanimate", "removal"]),
        // Ruling 18 (2026-12-23): a freeze on each attack is a repeatable lock.
        ("Frost Titan", &["removal", "stax"]),
        ("Kyren Negotiations", &["drain"]),
        ("Clamavus", &["anthem"]),
        ("Vraska, the Cutting Glare", &["removal"]),
        // Ruling 20 (2026-12-23): the card only puts itself back into the library.
        ("Enigma Sphinx", &["draw"]),
        ("Pull Through the Weft", &["ramp", "recursion"]),
        ("Confessor", &["lifegain"]),
        ("Polymorphist's Jest", &["wipe"]),
        ("Lady Sun", &["removal"]),
        ("Darksteel Mutation", &["removal"]),
        ("Instill Furor", &["removal"]),
        ("Seismic Shudder", &["wipe"]),
        ("Lush Growth", &["fixing"]),
        ("Dack Fayden, Helping Hand", &["cheat", "goad"]),
        ("Turntimber Symbiosis // Turntimber, Serpentine Wood", &["cheat", "selection"]),
        ("Twisted Fates", &["anthem", "counters", "removal"]),
        ("Titania's Song", &["stax"]),
        ("Sigurd, Jarl of Ravensthorpe", &["counters", "lifegain"]),
        ("Moment of Reckoning", &["reanimate", "recursion", "removal"]),
        ("Soulquake", &["recursion", "wipe"]),
        ("Willow Satyr", &["theft"]),
        ("Syr Konrad, the Grim", &["drain", "mill"]),
        ("Tenured Oilcaster", &["mill"]),
        ("Tawnos, Solemn Survivor", &["copy", "mill", "sac-outlet", "tokens"]),
        ("Highland Berserker", &["anthem"]),
        ("Broodlord", &["counters"]),
        ("Blossom Dryad", &["ramp", "untap"]),
        ("Icefeather Aven", &["removal"]),
        // 3a: the fight is the main effect; the conditional +1/+1 counter on the creature that fights is a rider on a one-shot
        // spell, which the labelling rule ("MAIN or REPEATABLE effect", roles_gold.toml header) and the blind 3a gold
        // labels (Ancient Animus, Savage Stomp) do not count. Convention 4's one-shot case is Arbor Armament, where the
        // counter is the main effect.
        ("Duel for Dominance", &["removal"]),
        ("Loki, the Deceiver", &["copy", "draw", "tokens"]),
        ("Legerdemain", &["theft"]),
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
        // Ruling 1 (2026-12-23): the recursion only returns the card itself.
        ("Adéwalé, Breaker of Chains", &["selection"]),
        ("Inspiring Paladin", &["anthem"]),
        // 3c: its fade-counter activation makes an opponent exile a card from their hand, read by the hand-exile rule as
        // hand disruption (a discard, the 3c gold label); the fade counters are still not `counters`.
        ("Parallax Nexus", &["discard"]),
        // Ruling 1 (2026-12-23): the recursion only returns the card itself.
        ("Tymaret, the Murder King", &["drain", "sac-outlet"]),
        ("Celestial Mantle", &["lifegain"]),
        ("Fire Shrine Keeper", &["removal"]),
        ("Destined Confrontation", &["wipe"]),
        ("Dream Leash", &["theft"]),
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

#[test]
fn a_rule_word_is_in_every_line_its_pattern_matches() {
    // RULE_WORDS only saves time: a line without the word must be one the pattern cannot match.
    let ids: BTreeSet<&str> = RULES.iter().map(|r| r.id).collect();
    let indexes = [index(), extra_index()];
    let mut lines: Vec<String> =
        indexes.iter().flat_map(|i| &i.cards).flat_map(|c| c.lines()).map(|(_, l)| l.to_lowercase()).collect();
    for fixture in ["adv_roles_nr_oracle.json", "adv_roles_nr2_oracle.json"] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(fixture);
        let v: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        for c in v["cards"].as_array().unwrap() {
            let faces = c["card_faces"].as_array().cloned().unwrap_or_default();
            for text in std::iter::once(c).chain(&faces).filter_map(|x| x["oracle_text"].as_str()) {
                lines.extend(text.lines().map(str::to_lowercase));
            }
        }
    }
    let mut seen = BTreeSet::new();
    for (rules, words) in roles::RULE_WORDS {
        for id in *rules {
            assert!(ids.contains(id) && seen.insert(*id), "{id}: unknown or listed twice");
            let rule = RULES.iter().find(|r| r.id == *id).unwrap();
            let pattern = fancy_regex::Regex::new(&format!("(?i){}", rule.pattern)).unwrap();
            let hits: Vec<_> = lines.iter().filter(|l| pattern.is_match(l).unwrap_or(false)).collect();
            assert!(!hits.is_empty(), "{id}: no fixture line exercises it");
            for l in hits {
                assert!(words.iter().any(|w| l.contains(w)), "{id}: matches without any of {words:?}: {l}");
            }
        }
    }
}
