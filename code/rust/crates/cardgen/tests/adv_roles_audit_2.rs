//! Second adversarial review of the 2026-12-23 role rules (commit 0e1cf638b). Every row is a real card with its real
//! Oracle text. All tests but the last two fail on that commit on purpose: each row is a confirmed wrong or missing role,
//! and the clause of the standard is named above its test. Roles come from the rules alone (no hand patches).

use cardgen::knowledge::{Card, Index};
use cardgen::roles::Classifier;
use std::sync::OnceLock;

const ORACLE: &str = r###"{"meta":{"schema":1,"bulk_updated_at":"2026-12-22T10:01:56+00:00"},"cards":[
{"name":"Mortuary","mana_cost":"{3}{B}","cmc":4.0,"type_line":"Enchantment","oracle_text":"Whenever a creature is put into your graveyard from the battlefield, put that card on top of your library.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8bd2af55-5a48-4300-a893-ae6cd548db24"},
{"name":"Seraph","mana_cost":"{6}{W}","cmc":7.0,"type_line":"Creature — Angel","oracle_text":"Flying\nWhenever a creature dealt damage by this creature this turn dies, put that card onto the battlefield under your control at the beginning of the next end step. Sacrifice the creature when you lose control of this creature.","power":"4","toughness":"4","colors":["W"],"color_identity":["W"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a1c50bd1-120d-44ac-af20-13a90fc991e6"},
{"name":"The Reaper, King No More","mana_cost":"{2/B}{2/R}{2/G}","cmc":6.0,"type_line":"Legendary Artifact Creature — Scarecrow","oracle_text":"When The Reaper enters, put a -1/-1 counter on each of up to two target creatures.\nWhenever a creature an opponent controls with a -1/-1 counter on it dies, you may put that card onto the battlefield under your control. Do this only once each turn.","power":"3","toughness":"3","colors":["B","G","R"],"color_identity":["B","G","R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"39b67a4d-6a87-41f0-a86f-b66671ccc20d"},
{"name":"Careful Consideration","mana_cost":"{2}{U}{U}","cmc":4.0,"type_line":"Instant","oracle_text":"Target player draws four cards, then discards three cards. If you cast this spell during your main phase, instead that player draws four cards, then discards two cards.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"2b34b361-7b0e-4464-874c-ceb501bc5ecc"},
{"name":"Smokestack","mana_cost":"{4}","cmc":4.0,"type_line":"Artifact","oracle_text":"At the beginning of your upkeep, you may put a soot counter on this artifact.\nAt the beginning of each player's upkeep, that player sacrifices a permanent of their choice for each soot counter on this artifact.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"fda61506-ed79-47fd-badd-639185297913"},
{"name":"Nicol Bolas, the Ravager // Nicol Bolas, the Arisen","cmc":4.0,"type_line":"Legendary Creature — Elder Dragon // Legendary Planeswalker — Bolas","color_identity":["B","R","U"],"keywords":["Flying","Transform"],"layout":"transform","legalities":{"commander":"legal"},"card_faces":[{"name":"Nicol Bolas, the Ravager","mana_cost":"{1}{U}{B}{R}","type_line":"Legendary Creature — Elder Dragon","oracle_text":"Flying\nWhen Nicol Bolas enters, each opponent discards a card.\n{4}{U}{B}{R}: Exile Nicol Bolas, then return him to the battlefield transformed under his owner's control. Activate only as a sorcery.","power":"4","toughness":"4","colors":["B","R","U"]},{"name":"Nicol Bolas, the Arisen","mana_cost":"","type_line":"Legendary Planeswalker — Bolas","oracle_text":"+2: Draw two cards.\n−3: Nicol Bolas deals 10 damage to target creature or planeswalker.\n−4: Put target creature or planeswalker card from a graveyard onto the battlefield under your control.\n−12: Exile all but the bottom card of target player's library.","loyalty":"7","colors":["B","R","U"]}],"oracle_id":"55e4b27e-5447-4fc2-8cae-a03e344600c6"},
{"name":"Necromancy","mana_cost":"{2}{B}","cmc":3.0,"type_line":"Enchantment","oracle_text":"You may cast this spell as though it had flash. If you cast it any time a sorcery couldn't have been cast, the controller of the permanent it becomes sacrifices it at the beginning of the next cleanup step.\nWhen this enchantment enters, if it's on the battlefield, it becomes an Aura with \"enchant creature put onto the battlefield with Necromancy.\" Put target creature card from a graveyard onto the battlefield under your control and attach this enchantment to it. When this enchantment leaves the battlefield, that creature's controller sacrifices it.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"699b192c-f3f2-4ac5-9ca9-e35bcf08ad8a"},
{"name":"Chthonian Nightmare","mana_cost":"{1}{B}","cmc":2.0,"type_line":"Enchantment","oracle_text":"When this enchantment enters, you get {E}{E}{E} (three energy counters).\nPay X {E}, Sacrifice a creature, Return this enchantment to its owner's hand: Return target creature card with mana value X from your graveyard to the battlefield. Activate only as a sorcery.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"c7a360f5-725e-4864-93cc-87f96f95975e"},
{"name":"Darigaaz Reincarnated","mana_cost":"{4}{B}{R}{G}","cmc":7.0,"type_line":"Legendary Creature — Dragon","oracle_text":"Flying, trample, haste\nIf Darigaaz would die, instead exile it with three egg counters on it.\nAt the beginning of your upkeep, if this card is exiled with an egg counter on it, remove an egg counter from it. Then if this card has no egg counters on it, return it to the battlefield.","power":"7","toughness":"7","colors":["B","G","R"],"color_identity":["B","G","R"],"keywords":["Flying","Haste","Trample"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"c2f42c67-ff88-4248-bfa5-79a18c6473d5"},
{"name":"Goblin Sappers","mana_cost":"{1}{R}","cmc":2.0,"type_line":"Creature — Goblin","oracle_text":"{R}{R}, {T}: Target creature you control can't be blocked this turn. Destroy it and this creature at end of combat.\n{R}{R}{R}{R}, {T}: Target creature you control can't be blocked this turn. Destroy it at end of combat.","power":"1","toughness":"1","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"9e095761-cdae-4ab2-b2d3-099b0b39600a"},
{"name":"Glyph of Destruction","mana_cost":"{R}","cmc":1.0,"type_line":"Instant","oracle_text":"Target blocking Wall you control gets +10/+0 until end of combat. Prevent all damage that would be dealt to it this turn. Destroy it at the beginning of the next end step.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"cca68900-2093-4cae-b757-efc7dd807e18"},
{"name":"The Eighth Doctor","mana_cost":"{4}{W}{U}","cmc":6.0,"type_line":"Legendary Creature — Time Lord Doctor","oracle_text":"When The Eighth Doctor enters, mill three cards.\nOnce during each of your turns, you may play a historic land or cast a historic permanent spell from your graveyard. If you do, it gains \"If this permanent would leave the battlefield, exile it instead of putting it anywhere else.\"","power":"4","toughness":"4","colors":["U","W"],"color_identity":["U","W"],"keywords":["Mill"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"0956bc16-ff04-4e96-8059-ef62afa2405f"},
{"name":"Rivaz of the Claw","mana_cost":"{1}{B}{R}","cmc":3.0,"type_line":"Legendary Creature — Lizard Warlock","oracle_text":"Menace\n{T}: Add two mana in any combination of colors. Spend this mana only to cast Dragon creature spells.\nOnce during each of your turns, you may cast a Dragon creature spell from your graveyard.\nWhenever you cast a Dragon creature spell from your graveyard, it gains \"When this creature dies, exile it.\"","power":"3","toughness":"3","colors":["B","R"],"color_identity":["B","R"],"keywords":["Menace"],"produced_mana":["B","G","R","U","W"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"ecff46b9-fcc9-4895-8b6f-c697fd15d01a"},
{"name":"Magar of the Magic Strings","mana_cost":"{1}{B}{R}","cmc":3.0,"type_line":"Legendary Creature — Minotaur Performer","oracle_text":"{1}{B}{R}: Note the name of target instant or sorcery card in your graveyard and put it onto the battlefield face down. It's a 3/3 creature with \"Whenever this creature deals combat damage to a player, you may create a copy of the card with the noted name. You may cast the copy without paying its mana cost\" and \"If this creature would leave the battlefield, exile it instead of putting it anywhere else.\"","power":"3","toughness":"3","colors":["B","R"],"color_identity":["B","R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f6fee76b-5c34-4e95-962d-d2b38fcef540"},
{"name":"Realmbreaker, the Invasion Tree","mana_cost":"{3}","cmc":3.0,"type_line":"Legendary Artifact","oracle_text":"{2}, {T}: Target opponent mills three cards. Put a land card from their graveyard onto the battlefield tapped under your control. It gains \"If this land would leave the battlefield, exile it instead of putting it anywhere else.\"\n{10}, {T}, Sacrifice Realmbreaker: Search your library for any number of Praetor cards, put them onto the battlefield, then shuffle.","colors":[],"color_identity":[],"keywords":["Mill"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"77398866-eebb-4091-b566-7726f8194a59"},
{"name":"Elemental Expressionist","mana_cost":"{U/R}{U/R}{U/R}{U/R}","cmc":4.0,"type_line":"Creature — Orc Wizard","oracle_text":"Magecraft — Whenever you cast or copy an instant or sorcery spell, choose target creature you control. Until end of turn, it gains \"If this creature would leave the battlefield, exile it instead of putting it anywhere else\" and \"When this creature is put into exile, create a 4/4 blue and red Elemental creature token.\" (Each instance of that ability triggers separately.)","power":"4","toughness":"4","colors":["R","U"],"color_identity":["R","U"],"keywords":["Magecraft"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"dfc45c58-821c-42f3-ab48-05b912748bdf"},
{"name":"Regenerations Restored","mana_cost":"{W}{U}","cmc":2.0,"type_line":"Enchantment","oracle_text":"Vanishing 12 (This enchantment enters with twelve time counters on it. At the beginning of your upkeep, remove a time counter from it. When the last is removed, sacrifice it.)\nWhenever one or more time counters are removed from this enchantment, scry 1 and you gain 1 life. Then if this enchantment has no time counters on it, exile it. When you do, take an extra turn after this one.","colors":["U","W"],"color_identity":["U","W"],"keywords":["Vanishing","Scry"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a1e691f3-a3e9-4cfa-a761-d7e020364dfa"},
{"name":"Demonlord of Ashmouth","mana_cost":"{2}{B}{B}","cmc":4.0,"type_line":"Creature — Demon","oracle_text":"Flying\nWhen this creature enters, exile it unless you sacrifice another creature.\nUndying (When this creature dies, if it had no +1/+1 counters on it, return it to the battlefield under its owner's control with a +1/+1 counter on it.)","power":"5","toughness":"4","colors":["B"],"color_identity":["B"],"keywords":["Flying","Undying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"049777d0-910d-46d2-9ca1-10277b2fb845"},
{"name":"The Foretold Soldier","mana_cost":"{2}{G}{G}","cmc":4.0,"type_line":"Creature — Alien Zombie Soldier","oracle_text":"This creature must be blocked if able.\nThis creature can't be blocked by more than one creature.\nWhenever this creature deals damage, exile it face down. It becomes foretold.\nForetell {1}{G} (During your turn, you may pay {2} and exile this card from your hand face down. Cast it on a later turn for its foretell cost.)","power":"6","toughness":"6","colors":["G"],"color_identity":["G"],"keywords":["Foretell"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"02a45719-ee4a-49c4-96ec-a140cd6e1547"},
{"name":"Meandering Towershell","mana_cost":"{3}{G}{G}","cmc":5.0,"type_line":"Creature — Turtle","oracle_text":"Islandwalk (This creature can't be blocked as long as defending player controls an Island.)\nWhenever this creature attacks, exile it. Return it to the battlefield under your control tapped and attacking at the beginning of the declare attackers step on your next turn.","power":"5","toughness":"9","colors":["G"],"color_identity":["G"],"keywords":["Landwalk","Islandwalk"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"45154dc6-ff0a-4e99-8528-689757d1778e"},
{"name":"Colfenor's Urn","mana_cost":"{3}","cmc":3.0,"type_line":"Artifact","oracle_text":"Whenever a creature with toughness 4 or greater is put into your graveyard from the battlefield, you may exile it.\nAt the beginning of the end step, if three or more cards have been exiled with this artifact, sacrifice it. If you do, return those cards to the battlefield under their owner's control.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"920c4df3-9517-44cd-8304-28b1ef69d60e"},
{"name":"Bag of Devouring","mana_cost":"{B}","cmc":1.0,"type_line":"Artifact","oracle_text":"Whenever you sacrifice another nontoken artifact or creature, exile it.\n{2}, {T}, Sacrifice another artifact or creature: Draw a card.\n{3}, {T}, Sacrifice this artifact: Roll a d10. Return up to X cards from among cards exiled with this artifact to their owners' hands, where X is the result.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"4443345d-a292-4394-97dd-0e6f4d9aedf7"},
{"name":"Kinzu of the Bleak Coven","mana_cost":"{4}{B}","cmc":5.0,"type_line":"Legendary Creature — Phyrexian Vampire","oracle_text":"Flying\nWhenever another nontoken creature you control dies, you may pay 2 life and exile it. If you do, create a token that's a copy of that creature, except it's 1/1 and has toxic 1. (Players dealt combat damage by it also get a poison counter.)","power":"5","toughness":"4","colors":["B"],"color_identity":["B"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"e4f4c41b-2533-497f-96bb-7083ef597268"},
{"name":"Timothar, Baron of Bats","mana_cost":"{4}{B}{B}","cmc":6.0,"type_line":"Legendary Creature — Vampire Noble","oracle_text":"Ward—Discard a card.\nWhenever another nontoken Vampire you control dies, you may pay {1} and exile it. If you do, create a 1/1 black Bat creature token with flying. It gains \"When this token deals combat damage to a player, sacrifice it and return the exiled card to the battlefield tapped.\"","power":"4","toughness":"4","colors":["B"],"color_identity":["B"],"keywords":["Ward"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"82e03151-3990-451c-99cc-c7d386872df2"},
{"name":"Eater of Virtue","mana_cost":"{1}","cmc":1.0,"type_line":"Legendary Artifact — Equipment","oracle_text":"Whenever equipped creature dies, exile it.\nEquipped creature gets +2/+0.\nAs long as a card exiled with Eater of Virtue has flying, equipped creature has flying. The same is true for first strike, double strike, deathtouch, haste, hexproof, indestructible, lifelink, menace, protection, reach, trample, and vigilance.\nEquip {1}","colors":[],"color_identity":[],"keywords":["Equip"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"b6f8cc3b-b8f1-4b1a-8768-eddcb0631d80"},
{"name":"Jungle Wurm","mana_cost":"{3}{G}{G}","cmc":5.0,"type_line":"Creature — Wurm","oracle_text":"Whenever this creature becomes blocked, it gets -1/-1 until end of turn for each creature blocking it beyond the first.","power":"5","toughness":"5","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"457705c9-5b0c-4c3a-89dd-80286fac6a6c"},
{"name":"Johtull Wurm","mana_cost":"{5}{G}","cmc":6.0,"type_line":"Creature — Wurm","oracle_text":"Whenever this creature becomes blocked, it gets -2/-1 until end of turn for each creature blocking it beyond the first.","power":"6","toughness":"6","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"ab5a8242-4e42-43e6-a6ee-eeb0a8db3d11"},
{"name":"Goblin Elite Infantry","mana_cost":"{1}{R}","cmc":2.0,"type_line":"Creature — Goblin Warrior","oracle_text":"Whenever this creature blocks or becomes blocked, it gets -1/-1 until end of turn.","power":"2","toughness":"2","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a6a8861c-b6fe-45a6-86e4-9160c36362ff"},
{"name":"Homarid","mana_cost":"{2}{U}","cmc":3.0,"type_line":"Creature — Homarid","oracle_text":"This creature enters with a tide counter on it.\nAt the beginning of your upkeep, put a tide counter on this creature.\nAs long as there is exactly one tide counter on this creature, it gets -1/-1.\nAs long as there are exactly three tide counters on this creature, it gets +1/+1.\nWhenever there are four or more tide counters on this creature, remove all tide counters from it.","power":"2","toughness":"2","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"5d02b0d9-cc53-4967-84bb-8b7f5c489b5c"},
{"name":"Mishra's War Machine","mana_cost":"{7}","cmc":7.0,"type_line":"Artifact Creature — Juggernaut","oracle_text":"Banding (Any creatures with banding, and up to one without, can attack in a band. Bands are blocked as a group. If any creatures with banding you control are blocking or being blocked by a creature, you divide that creature's combat damage, not its controller, among any of the creatures it's being blocked by or is blocking.)\nAt the beginning of your upkeep, this creature deals 3 damage to you unless you discard a card. If it deals damage to you this way, tap it.","power":"5","toughness":"5","colors":[],"color_identity":[],"keywords":["Banding"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"18b1f96f-de35-4f0a-8b0e-81576471fd15"},
{"name":"Ventifact Bottle","mana_cost":"{3}","cmc":3.0,"type_line":"Artifact","oracle_text":"{X}{1}, {T}: Put X charge counters on this artifact. Activate only as a sorcery.\nAt the beginning of your first main phase, if this artifact has a charge counter on it, tap it and remove all charge counters from it. Add {C} for each charge counter removed this way.","colors":[],"color_identity":[],"keywords":[],"produced_mana":["C"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8f167e2f-7b89-4ae2-8332-7c978f71522e"},
{"name":"Kumano's Pupils","mana_cost":"{4}{R}","cmc":5.0,"type_line":"Creature — Human Shaman","oracle_text":"If a creature dealt damage by this creature this turn would die, exile it instead.","power":"3","toughness":"3","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f7f8a186-313e-4a29-bf4e-b6a200dfd1ed"},
{"name":"Incendiary Oracle","mana_cost":"{1}{R}","cmc":2.0,"type_line":"Creature — Human Shaman","oracle_text":"{1}{R}: This creature gets +1/+0 until end of turn.\nIf a creature dealt damage by this creature this turn would die, exile it instead.","power":"2","toughness":"2","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"2c3ed6b9-1a2b-42ad-baa9-ee2a0ad505a7"},
{"name":"Djinn of Wishes","mana_cost":"{3}{U}{U}","cmc":5.0,"type_line":"Creature — Djinn","oracle_text":"Flying\nThis creature enters with three wish counters on it.\n{2}{U}{U}, Remove a wish counter from this creature: Reveal the top card of your library. You may play that card without paying its mana cost. If you don't, exile it.","power":"4","toughness":"4","colors":["U"],"color_identity":["U"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a34c3012-f787-4998-93c7-89c4decaa1ba"},
{"name":"Edward Kenway","mana_cost":"{2}{U}{B}{R}","cmc":5.0,"type_line":"Legendary Creature — Human Assassin Pirate","oracle_text":"At the beginning of your end step, create a Treasure token for each tapped Assassin, Pirate, and/or Vehicle you control.\nWhenever a Vehicle you control deals combat damage to a player, look at the top card of that player's library, then exile it face down. You may play that card for as long as it remains exiled.","power":"5","toughness":"5","colors":["B","R","U"],"color_identity":["B","R","U"],"keywords":["Treasure"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"b2fe6d17-d045-45c6-9ca2-21e73d2e38d2"},
{"name":"Gonti, Canny Acquisitor","mana_cost":"{2}{B}{G}{U}","cmc":5.0,"type_line":"Legendary Creature — Aetherborn Rogue","oracle_text":"Spells you cast but don't own cost {1} less to cast.\nWhenever one or more creatures you control deal combat damage to a player, look at the top card of that player's library, then exile it face down. You may play that card for as long as it remains exiled, and mana of any type can be spent to cast that spell.","power":"5","toughness":"5","colors":["B","G","U"],"color_identity":["B","G","U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"7923ef4a-b1be-4f6a-b17b-4eab101390de"},
{"name":"Klaw, Master of Sound","mana_cost":"{2}{B}","cmc":3.0,"type_line":"Legendary Creature — Elemental Rogue Villain","oracle_text":"Deathtouch\nWhenever you play a card from exile, Klaw gains indestructible until end of turn.\nWhenever Klaw deals combat damage to a player, look at the top card of that player's library, then exile it face down. You may play it for as long as it remains exiled. Mana of any type can be spent to cast a spell this way.","power":"3","toughness":"3","colors":["B"],"color_identity":["B"],"keywords":["Deathtouch"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8eaa8833-ab9e-4bd8-92de-63e195b8d912"},
{"name":"Dream-Thief's Bandana","mana_cost":"{2}","cmc":2.0,"type_line":"Artifact — Equipment","oracle_text":"Whenever equipped creature deals combat damage to a player, look at the top card of their library, then exile it face down. For as long as it remains exiled, you may play it, and mana of any type can be spent to cast that spell.\nEquip {1}","colors":[],"color_identity":[],"keywords":["Equip"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"3c958b5f-680b-45fc-8c3d-27b23677436e"},
{"name":"Urianger Augurelt","mana_cost":"{W}{U}","cmc":2.0,"type_line":"Legendary Creature — Elf Advisor","oracle_text":"Whenever you play a land from exile or cast a spell from exile, you gain 2 life.\nDraw Arcanum — {T}: Look at the top card of your library. You may exile it face down.\nPlay Arcanum — {T}: Until end of turn, you may play cards exiled with Urianger Augurelt. Spells you cast this way cost {2} less to cast.","power":"1","toughness":"3","colors":["U","W"],"color_identity":["U","W"],"keywords":["Draw Arcanum","Play Arcanum"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"7ca584e7-4621-4b4e-a381-a0051acbf66a"},
{"name":"Grolnok, the Omnivore","mana_cost":"{2}{G}{U}","cmc":4.0,"type_line":"Legendary Creature — Frog","oracle_text":"Whenever a Frog you control attacks, mill three cards.\nWhenever a permanent card is put into your graveyard from your library, exile it with a croak counter on it.\nYou may play lands and cast spells from among cards you own in exile with croak counters on them.","power":"3","toughness":"3","colors":["G","U"],"color_identity":["G","U"],"keywords":["Mill"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"53029460-50a0-4934-8fa9-0271517cd5d0"},
{"name":"The Creation of Avacyn","mana_cost":"{1}{B}{B}","cmc":3.0,"type_line":"Enchantment — Saga","oracle_text":"(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI — Search your library for a card, exile it face down, then shuffle.\nII — Turn the exiled card face up. If it's a creature card, you lose life equal to its mana value.\nIII — You may put the exiled card onto the battlefield if it's a creature card. If you don't put it onto the battlefield, put it into its owner's hand.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"saga","legalities":{"commander":"legal"},"oracle_id":"7f32344f-06d8-4862-bfeb-f90a3e1d7fc2"},
{"name":"Hoarding Dragon","mana_cost":"{3}{R}{R}","cmc":5.0,"type_line":"Creature — Dragon","oracle_text":"Flying\nWhen this creature enters, you may search your library for an artifact card, exile it, then shuffle.\nWhen this creature dies, you may put the exiled card into its owner's hand.","power":"4","toughness":"4","colors":["R"],"color_identity":["R"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d36d3c93-ed24-4447-9d15-3071f5c0989b"},
{"name":"Kayla's Music Box","mana_cost":"{2}","cmc":2.0,"type_line":"Legendary Artifact","oracle_text":"{W}, {T}: Look at the top card of your library, then exile it face down. (You may look at it any time.)\n{T}: Until end of turn, you may play cards you own exiled with Kayla's Music Box.","colors":[],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8110f15d-82db-4299-a959-09c22475daec"},
{"name":"Priority Boarding","mana_cost":"{2}{R}","cmc":3.0,"type_line":"Enchantment","oracle_text":"Whenever you roll a die, you may reveal the top card of your library. Do this only once each turn. Whenever you reveal a card with mana value less than the result this way, you may exile it. If you do, you may play it this turn.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"68a9565e-0000-49c9-8036-bc242d6d465e"},
{"name":"Eye of the Storm","mana_cost":"{5}{U}{U}","cmc":7.0,"type_line":"Enchantment","oracle_text":"Whenever a player casts an instant or sorcery card, exile it. Then that player copies each instant or sorcery card exiled with this enchantment. For each copy, the player may cast the copy without paying its mana cost.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"01f8db27-1191-488e-b0d5-172821613c15"},
{"name":"Rootwater Thief","mana_cost":"{1}{U}","cmc":2.0,"type_line":"Creature — Merfolk Rogue","oracle_text":"{U}: This creature gains flying until end of turn.\nWhenever this creature deals combat damage to a player, you may pay {2}. If you do, search that player's library for a card and exile it, then the player shuffles.","power":"1","toughness":"2","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"68abaca6-a86a-46e3-b5b8-9860bb6425d2"},
{"name":"Thada Adel, Acquisitor","mana_cost":"{1}{U}{U}","cmc":3.0,"type_line":"Legendary Creature — Merfolk Rogue","oracle_text":"Islandwalk (This creature can't be blocked as long as defending player controls an Island.)\nWhenever Thada Adel deals combat damage to a player, search that player's library for an artifact card and exile it. Then that player shuffles. Until end of turn, you may play that card.","power":"2","toughness":"2","colors":["U"],"color_identity":["U"],"keywords":["Landwalk","Islandwalk"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a9a84fbb-0972-4a3d-bdae-a3b01219b35d"},
{"name":"Flaying Tendrils","mana_cost":"{1}{B}{B}","cmc":3.0,"type_line":"Sorcery","oracle_text":"Devoid (This card has no color.)\nAll creatures get -2/-2 until end of turn. If a creature would die this turn, exile it instead.","colors":[],"color_identity":["B"],"keywords":["Devoid"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"cc2d016a-af44-427b-a25a-593274369449"},
{"name":"Anger of the Gods","mana_cost":"{1}{R}{R}","cmc":3.0,"type_line":"Sorcery","oracle_text":"Anger of the Gods deals 3 damage to each creature. If a creature dealt damage this way would die this turn, exile it instead.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"3a7fe095-8278-4b1d-bec4-19b35bdcdd1b"},
{"name":"Crush the Weak","mana_cost":"{2}{R}","cmc":3.0,"type_line":"Sorcery","oracle_text":"Crush the Weak deals 2 damage to each creature. If a creature dealt damage this way would die this turn, exile it instead.\nForetell {R} (During your turn, you may pay {2} and exile this card from your hand face down. Cast it on a later turn for its foretell cost.)","colors":["R"],"color_identity":["R"],"keywords":["Foretell"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"4aa119f7-d411-4188-956e-547f7d14e789"},
{"name":"Malicious Malfunction","mana_cost":"{1}{B}{B}","cmc":3.0,"type_line":"Sorcery","oracle_text":"All creatures get -2/-2 until end of turn. If a creature would die this turn, exile it instead.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"c7ecaa1a-fbf7-436b-a1c9-d7810b0dc5dc"},
{"name":"Yamabushi's Storm","mana_cost":"{1}{R}","cmc":2.0,"type_line":"Sorcery","oracle_text":"Yamabushi's Storm deals 1 damage to each creature. If a creature dealt damage this way would die this turn, exile it instead.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"3dfeb0c5-85d6-48fb-b924-d7b77f4b89d6"},
{"name":"Command the Dreadhorde","mana_cost":"{4}{B}{B}","cmc":6.0,"type_line":"Sorcery","oracle_text":"Choose any number of target creature and/or planeswalker cards in graveyards. Command the Dreadhorde deals damage to you equal to the total mana value of those cards. Put them onto the battlefield under your control.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"198d31e4-1ae1-4bf9-a05a-7fa45c0aeddb"},
{"name":"Breach the Multiverse","mana_cost":"{5}{B}{B}","cmc":7.0,"type_line":"Sorcery","oracle_text":"Each player mills ten cards. For each player, choose a creature or planeswalker card in that player's graveyard. Put those cards onto the battlefield under your control. Then each creature you control becomes a Phyrexian in addition to its other types.","colors":["B"],"color_identity":["B"],"keywords":["Mill"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"ebbd5b9c-07ff-4b42-81c2-ba09539f3a42"},
{"name":"Rescue from the Underworld","mana_cost":"{4}{B}","cmc":5.0,"type_line":"Instant","oracle_text":"As an additional cost to cast this spell, sacrifice a creature.\nChoose target creature card in your graveyard. Return that card and the sacrificed card to the battlefield under your control at the beginning of your next upkeep. Exile Rescue from the Underworld.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"7217ea53-3685-48d6-9df1-58a551f8c979"},
{"name":"Too Evil to Stay Dead","mana_cost":"{2}{B}","cmc":3.0,"type_line":"Sorcery","oracle_text":"Teamwork 4 (As an additional cost to cast this spell, you may tap any number of creatures you control with total power 4 or more.)\nChoose target creature card in your graveyard with mana value 4 or less. If this spell was cast using teamwork, instead choose target creature card in your graveyard. Return the chosen card to the battlefield.","colors":["B"],"color_identity":["B"],"keywords":["Teamwork"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"e50fecff-8872-42f5-8882-41ad13d9d1ae"},
{"name":"The War in Heaven","mana_cost":"{3}{B}{B}{B}","cmc":6.0,"type_line":"Enchantment — Saga","oracle_text":"(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI — You draw three cards and you lose 3 life.\nII — Mill three cards.\nIII — Choose up to three target creature cards with total mana value 8 or less in your graveyard. Return each of them to the battlefield with a necrodermis counter on it. They're artifacts in addition to their other types.","colors":["B"],"color_identity":["B"],"keywords":["Mill"],"layout":"saga","legalities":{"commander":"legal"},"oracle_id":"5924cbb0-19b5-449c-a7c5-722e744a54f8"},
{"name":"Rejoin the Fight","mana_cost":"{5}{B}","cmc":6.0,"type_line":"Sorcery","oracle_text":"Mill three cards. Then starting with the next opponent in turn order, each opponent chooses a creature card in your graveyard that hasn't been chosen. Return each card chosen this way to the battlefield under your control.","colors":["B"],"color_identity":["B"],"keywords":["Mill"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d22ea32b-2128-4dcc-8b1c-c4c52f0b2f45"},
{"name":"Wake to Slaughter","mana_cost":"{3}{B}{R}","cmc":5.0,"type_line":"Sorcery","oracle_text":"Choose up to two target creature cards in your graveyard. An opponent chooses one of them. Return that card to your hand. Return the other to the battlefield under your control. It gains haste. Exile it at the beginning of the next end step.\nFlashback {4}{B}{R} (You may cast this card from your graveyard for its flashback cost. Then exile it.)","colors":["B","R"],"color_identity":["B","R"],"keywords":["Flashback"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"78eb5399-8c8b-4310-b585-e4ccd9d7c9cc"},
{"name":"Krovikan Vampire","mana_cost":"{3}{B}{B}","cmc":5.0,"type_line":"Creature — Vampire","oracle_text":"At the beginning of each end step, if a creature dealt damage by this creature this turn died, put that card onto the battlefield under your control. Sacrifice it when you lose control of this creature.","power":"3","toughness":"3","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8fa93c01-f9ea-4d48-a040-418d1ca6be19"},
{"name":"The Kami War // O-Kagachi Made Manifest","cmc":6.0,"type_line":"Enchantment — Saga // Enchantment Creature — Dragon Spirit","color_identity":["B","G","R","U","W"],"keywords":["Flying","Transform","Trample"],"layout":"transform","legalities":{"commander":"legal"},"card_faces":[{"name":"The Kami War","mana_cost":"{1}{W}{U}{B}{R}{G}","type_line":"Enchantment — Saga","oracle_text":"(As this Saga enters and after your draw step, add a lore counter.)\nI — Exile target nonland permanent an opponent controls.\nII — Return up to one other target nonland permanent to its owner's hand. Then each opponent discards a card.\nIII — Exile this Saga, then return it to the battlefield transformed under your control.","colors":["B","G","R","U","W"]},{"name":"O-Kagachi Made Manifest","mana_cost":"","type_line":"Enchantment Creature — Dragon Spirit","oracle_text":"O-Kagachi Made Manifest is all colors.\nFlying, trample\nWhenever this creature attacks, defending player chooses a nonland card in your graveyard. Return that card to your hand. This creature gets +X/+0 until end of turn, where X is the mana value of that card.","power":"6","toughness":"6","colors":["B","G","R","U","W"]}],"oracle_id":"4d23b22b-31a5-4eec-b894-2dd5a7138c5a"},
{"name":"Daretti, Rocketeer Engineer","mana_cost":"{4}{R}","cmc":5.0,"type_line":"Legendary Creature — Goblin Artificer","oracle_text":"Daretti's power is equal to the greatest mana value among artifacts you control.\nWhenever Daretti enters or attacks, choose target artifact card in your graveyard. You may sacrifice an artifact. If you do, return the chosen card to the battlefield.","power":"*","toughness":"5","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"0eb1d539-6301-46b0-903e-487eda34253f"},
{"name":"Song of Inspiration","mana_cost":"{3}{G}{G}","cmc":5.0,"type_line":"Instant","oracle_text":"Choose up to two target permanent cards in your graveyard. Roll a d20 and add the total mana value of those cards.\n1—14 | Return those cards to your hand.\n15+ | Return those cards to your hand. You gain life equal to their total mana value.","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"bdb80d7b-672c-4e2a-b93b-9b96721b93f2"},
{"name":"Aberrant Mind Sorcerer","mana_cost":"{4}{U}","cmc":5.0,"type_line":"Creature — Human Elf Shaman Sorcerer","oracle_text":"Psionic Spells — When this creature enters, choose target instant or sorcery card in your graveyard, then roll a d20.\n1—9 | You may put that card on top of your library.\n10—20 | Return that card to your hand.","power":"3","toughness":"4","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"753ead8c-f3f8-42fe-931d-79f5ee3ece54"},
{"name":"Phyrexian Grimoire","mana_cost":"{3}","cmc":3.0,"type_line":"Artifact — Book","oracle_text":"{4}, {T}: Target opponent chooses one of the top two cards of your graveyard. Exile that card and put the other one into your hand.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"090052a8-9e5b-4024-881f-5f8b65db7aa7"},
{"name":"Spirit-Sister's Call","mana_cost":"{3}{W}{B}","cmc":5.0,"type_line":"Enchantment","oracle_text":"At the beginning of your end step, choose target permanent card in your graveyard. You may sacrifice a permanent that shares a card type with the chosen card. If you do, return the chosen card from your graveyard to the battlefield and it gains \"If this permanent would leave the battlefield, exile it instead of putting it anywhere else.\"","colors":["B","W"],"color_identity":["B","W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"83914a83-4de2-4d64-9770-f68a12014167"},
{"name":"Sudden Salvation","mana_cost":"{2}{W}{W}","cmc":4.0,"type_line":"Instant","oracle_text":"Choose up to three target permanent cards in graveyards that were put there from the battlefield this turn. Return them to the battlefield tapped under their owners' control. You draw a card for each opponent who controls one or more of those permanents.","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a5b0f351-5536-41ec-aa09-1e5344a0effb"},
{"name":"Yomiji, Who Bars the Way","mana_cost":"{5}{W}{W}","cmc":7.0,"type_line":"Legendary Creature — Spirit","oracle_text":"Whenever a legendary permanent other than Yomiji is put into a graveyard from the battlefield, return that card to its owner's hand.","power":"4","toughness":"4","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"438be2fa-5f8d-42ff-894a-671ba4221196"},
{"name":"Tyrant of Discord","mana_cost":"{4}{R}{R}{R}","cmc":7.0,"type_line":"Creature — Elemental","oracle_text":"When this creature enters, target opponent chooses a permanent they control at random and sacrifices it. If a nonland permanent is sacrificed this way, repeat this process.","power":"7","toughness":"7","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"ce1bf2c4-93d5-41e3-a450-6b95fad7dd21"},
{"name":"Parasitic Implant","mana_cost":"{3}{B}","cmc":4.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nAt the beginning of your upkeep, enchanted creature's controller sacrifices it and you create a 1/1 colorless Phyrexian Myr artifact creature token.","colors":["B"],"color_identity":["B"],"keywords":["Enchant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"4fc0f58c-5f7f-4a32-8f14-cae696672beb"},
{"name":"Lingering Death","mana_cost":"{1}{B}","cmc":2.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nAt the beginning of the end step of enchanted creature's controller, that player sacrifices that creature.","colors":["B"],"color_identity":["B"],"keywords":["Enchant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"53463d3d-fa97-46fb-a73b-35bb0e0dac72"},
{"name":"Reality Acid","mana_cost":"{2}{U}","cmc":3.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant permanent\nVanishing 3 (This Aura enters with three time counters on it. At the beginning of your upkeep, remove a time counter from it. When the last is removed, sacrifice it.)\nWhen this Aura leaves the battlefield, enchanted permanent's controller sacrifices it.","colors":["U"],"color_identity":["U"],"keywords":["Vanishing","Enchant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"232c297d-71b6-429f-99df-39a11dbcea40"},
{"name":"Malik, Grim Manipulator","mana_cost":"{2}{R}{W}{B}","cmc":5.0,"type_line":"Legendary Creature — Human Rogue","oracle_text":"When Malik, Grim Manipulator enters, you and target opponent each secretly choose a creature that player controls. Then those choices are revealed, and that player sacrifices those creatures.\nWhenever an opponent sacrifices a creature, you create a Treasure token.","power":"4","toughness":"3","colors":["B","R","W"],"color_identity":["B","R","W"],"keywords":["Treasure"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"416608a1-89a4-44ce-8fd0-fab6b023d3d4"},
{"name":"Duskmantle Seer","mana_cost":"{2}{U}{B}","cmc":4.0,"type_line":"Creature — Vampire Wizard","oracle_text":"Flying\nAt the beginning of your upkeep, each player reveals the top card of their library, loses life equal to that card's mana value, then puts it into their hand.","power":"4","toughness":"4","colors":["B","U"],"color_identity":["B","U"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d8d9c7e2-8ae7-4e1c-9859-bb3b85a48117"},
{"name":"Keen Duelist","mana_cost":"{1}{B}","cmc":2.0,"type_line":"Creature — Human Wizard","oracle_text":"At the beginning of your upkeep, you and target opponent each reveal the top card of your library. You each lose life equal to the mana value of the card revealed by the other player. You each put the card you revealed into your hand.","power":"2","toughness":"2","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"b8602f19-6fc2-43c4-b0c4-2cd11d5dbda2"},
{"name":"Celestial Armor","mana_cost":"{2}{W}","cmc":3.0,"type_line":"Artifact — Equipment","oracle_text":"Flash (You may cast this spell any time you could cast an instant.)\nWhen this Equipment enters, attach it to target creature you control. That creature gains hexproof and indestructible until end of turn.\nEquipped creature gets +2/+0 and has flying.\nEquip {3}{W} ({3}{W}: Attach to target creature you control. Equip only as a sorcery.)","colors":["W"],"color_identity":["W"],"keywords":["Equip","Flash"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"4f1b68d7-7d16-4bb1-af5f-f1708b23ca73"},
{"name":"Stolen Stark Tech","mana_cost":"{1}{B}","cmc":2.0,"type_line":"Artifact — Equipment","oracle_text":"Flash\nWhen this Equipment enters, attach it to target creature you control. That creature gains indestructible until end of turn. (Damage and effects that say \"destroy\" don't destroy it.)\nEquipped creature gets +1/+0.\nEquip {1} ({1}: Attach to target creature you control. Equip only as a sorcery.)","colors":["B"],"color_identity":["B"],"keywords":["Equip","Flash"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"51023277-5434-4913-b9dc-df2a3fde1652"},
{"name":"Bladed Battle-Fan","mana_cost":"{1}{B}","cmc":2.0,"type_line":"Artifact — Equipment","oracle_text":"Flash\nWhen this Equipment enters, attach it to target creature you control. That creature gains indestructible until end of turn.\nEquipped creature gets +1/+0.\nEquip {1} ({1}: Attach to target creature you control. Equip only as a sorcery.)","colors":["B"],"color_identity":["B"],"keywords":["Equip","Flash"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"c4614b6c-5e77-465f-996f-504121ea8eff"},
{"name":"Illvoi Light Jammer","mana_cost":"{1}{U}","cmc":2.0,"type_line":"Artifact — Equipment","oracle_text":"Flash\nWhen this Equipment enters, attach it to target creature you control. That creature gains hexproof until end of turn. (It can't be the target of spells or abilities your opponents control.)\nEquipped creature gets +1/+2.\nEquip {3}","colors":["U"],"color_identity":["U"],"keywords":["Equip","Flash"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"cbc0b136-544d-45a6-be3e-cd21a573bf19"},
{"name":"Silver Shroud Costume","mana_cost":"{2}","cmc":2.0,"type_line":"Artifact — Equipment","oracle_text":"Flash\nWhen this Equipment enters, attach it to target creature you control. That creature gains shroud until end of turn. (It can't be the target of spells or abilities.)\nEquipped creature can't be blocked.\nEquip {3}","colors":[],"color_identity":[],"keywords":["Equip","Flash"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"b40138c3-48bc-4825-ae48-5fea95304088"},
{"name":"Chani, Blade of Sietch Tabr","mana_cost":"{3}{R}{G}","cmc":5.0,"type_line":"Legendary Creature — Human Warrior","oracle_text":"Double strike\nYou may play an additional land on each of your turns.\nLandfall — Whenever a land you control enters, put a +1/+1 counter on target creature. If that land is a Desert, that creature gains vigilance, hexproof, and haste until end of turn.","power":"3","toughness":"3","colors":["G","R"],"color_identity":["G","R"],"keywords":["Double strike","Landfall"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"029f91b8-f5da-4ebb-835d-b6e42cffceaa"},
{"name":"Taranika, Akroan Veteran","mana_cost":"{1}{W}{W}","cmc":3.0,"type_line":"Legendary Creature — Human Soldier","oracle_text":"Vigilance\nWhenever Taranika attacks, untap another target creature you control. Until end of turn, that creature has base power and toughness 4/4 and gains indestructible.","power":"3","toughness":"3","colors":["W"],"color_identity":["W"],"keywords":["Vigilance"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"1e3c1920-7bf5-44f9-b1ff-b17d6420e69b"},
{"name":"Built to Last","mana_cost":"{W}","cmc":1.0,"type_line":"Instant","oracle_text":"Target creature gets +2/+2 until end of turn. If it's an artifact creature, it gains indestructible until end of turn. (Damage and effects that say \"destroy\" don't destroy it.)","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"403e554b-72a5-48b3-acea-0b4062ffb913"},
{"name":"Shell Shield","mana_cost":"{U}","cmc":1.0,"type_line":"Instant","oracle_text":"Kicker {1} (You may pay an additional {1} as you cast this spell.)\nTarget creature you control gets +0/+3 until end of turn. If this spell was kicked, that creature also gains hexproof until end of turn. (It can't be the target of spells or abilities your opponents control.)","colors":["U"],"color_identity":["U"],"keywords":["Kicker"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"73535033-2875-4a82-98d5-84548e349f13"},
{"name":"Crumb and Get It","mana_cost":"{W}","cmc":1.0,"type_line":"Instant","oracle_text":"Gift a Food (You may promise an opponent a gift as you cast this spell. If you do, they create a Food token before its other effects. It's an artifact with \"{2}, {T}, Sacrifice this token: You gain 3 life.\")\nTarget creature you control gets +2/+2 until end of turn. If the gift was promised, that creature also gains indestructible until end of turn.","colors":["W"],"color_identity":["W"],"keywords":["Gift","Food"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"93596258-bb44-4aa3-833d-9a0ab16b5ec1"},
{"name":"Curse of Exhaustion","mana_cost":"{2}{W}{W}","cmc":4.0,"type_line":"Enchantment — Aura Curse","oracle_text":"Enchant player\nEnchanted player can't cast more than one spell each turn.","colors":["W"],"color_identity":["W"],"keywords":["Enchant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"6659fae5-09d9-4095-8de3-643afd6ad3be"},
{"name":"Brand of Ill Omen","mana_cost":"{3}{R}","cmc":4.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nCumulative upkeep {R} (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)\nEnchanted creature's controller can't cast creature spells.","colors":["R"],"color_identity":["R"],"keywords":["Enchant","Cumulative upkeep"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"947bd180-ee95-4db4-b5d9-432428018eb8"},
{"name":"Part in Friendship","mana_cost":"{4}{G}","cmc":5.0,"type_line":"Enchantment","oracle_text":"Whenever a nontoken creature you control dies, reveal cards from the top of your library until you reveal a creature card. If its mana value is less than or equal to the number of lands you control, put it onto the battlefield. Otherwise, put it into your hand. Put the rest on the bottom of your library in a random order. This ability triggers only once each turn.","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"e1a9c467-2d64-4e11-adf3-7333c923b187"},
{"name":"Flame-Wreathed Phoenix","mana_cost":"{2}{R}{R}","cmc":4.0,"type_line":"Creature — Phoenix","oracle_text":"Flying\nTribute 2 (As this creature enters, an opponent of your choice may put two +1/+1 counters on it.)\nWhen this creature enters, if tribute wasn't paid, it gains haste and \"When this creature dies, return it to its owner's hand.\"","power":"3","toughness":"3","colors":["R"],"color_identity":["R"],"keywords":["Flying","Tribute"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"24b9204f-ecc8-472e-9296-f999adf1ab1b"},
{"name":"Fatigue","mana_cost":"{1}{U}","cmc":2.0,"type_line":"Sorcery","oracle_text":"Target player skips their next draw step.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"0a88dcb6-a391-408f-8bfc-7b5b2cc34267"},
{"name":"Stormwild Capridor","mana_cost":"{2}{W}","cmc":3.0,"type_line":"Creature — Bird Goat","oracle_text":"Flying\nIf noncombat damage would be dealt to this creature, prevent that damage. Put a +1/+1 counter on this creature for each 1 damage prevented this way.","power":"1","toughness":"3","colors":["W"],"color_identity":["W"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"2e83e8c8-adc4-4e33-9f8b-966b7231a6c9"},
{"name":"Obzedat, Ghost Council","mana_cost":"{1}{W}{W}{B}{B}","cmc":5.0,"type_line":"Legendary Creature — Spirit Advisor","oracle_text":"When Obzedat enters, target opponent loses 2 life and you gain 2 life.\nAt the beginning of your end step, you may exile Obzedat. If you do, return it to the battlefield under its owner's control at the beginning of your next upkeep. It gains haste.","power":"5","toughness":"5","colors":["B","W"],"color_identity":["B","W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"6c3df703-e96a-4ee4-b449-b8e1e3460bd3"}
]}"###;

fn index() -> &'static Index {
    static INDEX: OnceLock<Index> = OnceLock::new();
    INDEX.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("cardgen-adv-roles-audit-2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("oracle.json"), ORACLE).unwrap();
        let index = Index::load(&dir.join("oracle.json")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        index
    })
}

fn card(name: &str) -> &'static Card {
    let hits: Vec<&Card> = index().cards.iter().filter(|c| c.raw.name == name).collect();
    assert_eq!(hits.len(), 1, "{name}: one card expected");
    hits[0]
}

/// `(card, roles it must have, roles it must not have)`; every wrong row is listed, not only the first.
fn check(rows: &[(&str, &str, &str)]) {
    let classifier = Classifier::new().unwrap();
    let mut wrong = Vec::new();
    for (name, has, not) in rows {
        let roles = classifier.classify(card(name)).unwrap().roles;
        for role in has.split_whitespace().filter(|r| !roles.iter().any(|x| x == r)) {
            wrong.push(format!("{name}: lacks {role} (roles {roles:?})"));
        }
        for role in not.split_whitespace().filter(|r| roles.iter().any(|x| x == r)) {
            wrong.push(format!("{name}: has {role} (roles {roles:?})"));
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// C4. `RULE_WORDS` lets `dies-to-hand` and `dies-return` read only lines with "return", so their "put" alternatives
/// never fire.
#[test]
fn the_put_wordings_of_dies_return_are_reachable() {
    check(&[
        ("Mortuary", "recursion", ""),
        ("Seraph", "reanimate", ""),
        ("The Reaper, King No More", "reanimate removal counters", ""),
    ]);
}

/// JD ruling 11: cards drawn (four) > cards discarded (two) + 1 when cast in the main phase.
#[test]
fn careful_consideration_nets_a_card_in_the_main_phase() {
    check(&[("Careful Consideration", "draw", "")]);
}

/// JD ruling 8: "wipe and not removal", X each included.
#[test]
fn a_variable_sacrifice_each_is_wipe_and_not_removal() {
    check(&[("Smokestack", "wipe", "removal")]);
}

/// At most four, main effects first; C4: a creature card put onto the battlefield is `reanimate`.
#[test]
fn the_cap_keeps_the_reanimation_of_nicol_bolas() {
    check(&[("Nicol Bolas, the Ravager // Nicol Bolas, the Arisen", "reanimate discard draw removal", "")]);
}

/// C4: `reanimate` is creature cards onto the battlefield, `recursion` is hand, library or noncreature permanents.
/// "Return this enchantment to its owner's hand" is a cost paid from the battlefield.
#[test]
fn a_creature_only_return_is_not_recursion() {
    check(&[("Necromancy", "reanimate", "recursion"), ("Chthonian Nightmare", "sac-outlet reanimate", "recursion")]);
}

/// `removal` = "removes or neutralises one opposing permanent"; same class as Nine Lives, Gloomshrieker, Mogg Cannon
/// and Moira.
#[test]
fn ending_or_replacing_your_own_permanent_is_not_removal() {
    check(&[
        ("Darigaaz Reincarnated", "", "removal"),
        ("Goblin Sappers", "evasion", "removal"),
        ("Glyph of Destruction", "protection", "removal"),
        ("The Eighth Doctor", "mill recursion", "removal"),
        ("Rivaz of the Claw", "ramp recursion", "removal"),
        ("Magar of the Magic Strings", "", "removal"),
        ("Realmbreaker, the Invasion Tree", "tutor mill cheat", "removal"),
        ("Elemental Expressionist", "tokens", "removal"),
        ("Regenerations Restored", "extra-phase", "removal"),
        ("Demonlord of Ashmouth", "", "removal"),
        ("The Foretold Soldier", "", "removal"),
        ("Meandering Towershell", "", "removal"),
        ("Colfenor's Urn", "", "removal"),
        ("Bag of Devouring", "sac-outlet", "removal"),
        ("Kinzu of the Bleak Coven", "copy tokens", "removal"),
        ("Timothar, Baron of Bats", "tokens", "removal"),
        ("Eater of Virtue", "", "removal"),
        ("Jungle Wurm", "", "removal"),
        ("Johtull Wurm", "", "removal"),
        ("Goblin Elite Infantry", "", "removal"),
        ("Homarid", "", "removal"),
        ("Mishra's War Machine", "", "removal"),
        ("Ventifact Bottle", "ramp", "removal"),
        ("Kumano's Pupils", "", "removal"),
        ("Incendiary Oracle", "", "removal"),
    ]);
}

/// `removal` = "one opposing permanent"; a card in a library, a graveyard or on the stack is none.
#[test]
fn exiling_a_card_that_is_no_permanent_is_not_removal() {
    check(&[
        ("Djinn of Wishes", "", "removal"),
        ("Edward Kenway", "tokens draw", "removal"),
        ("Gonti, Canny Acquisitor", "ramp draw", "removal"),
        ("Klaw, Master of Sound", "draw", "removal"),
        ("Dream-Thief's Bandana", "draw", "removal"),
        ("Urianger Augurelt", "draw", "removal"),
        ("Grolnok, the Omnivore", "mill", "removal"),
        ("The Creation of Avacyn", "tutor", "removal"),
        ("Hoarding Dragon", "tutor", "removal"),
        ("Kayla's Music Box", "", "removal"),
        ("Priority Boarding", "", "removal"),
        ("Eye of the Storm", "", "removal"),
        ("Rootwater Thief", "", "removal"),
        ("Thada Adel, Acquisitor", "", "removal"),
    ]);
}

/// Gold (Flaying Tendrils is `wipe` only): the exile-instead rider adds no role.
#[test]
fn the_exile_rider_of_a_sweeper_is_not_removal() {
    check(&[
        ("Flaying Tendrils", "wipe", "removal"),
        ("Anger of the Gods", "wipe", "removal"),
        ("Crush the Weak", "wipe", "removal"),
        ("Malicious Malfunction", "wipe", "removal"),
        ("Yamabushi's Storm", "wipe", "removal"),
    ]);
}

/// C4, the wording class of Gruesome Menagerie and Sinister Waltz.
#[test]
fn creature_cards_chosen_in_a_graveyard_come_back() {
    check(&[
        ("Command the Dreadhorde", "reanimate", ""),
        ("Breach the Multiverse", "reanimate mill", ""),
        ("Rescue from the Underworld", "reanimate", ""),
        ("Too Evil to Stay Dead", "reanimate", ""),
        ("The War in Heaven", "reanimate draw mill", "wipe"),
        ("Rejoin the Fight", "reanimate mill", "wipe"),
        ("Wake to Slaughter", "reanimate recursion", "removal"),
        ("Krovikan Vampire", "reanimate", ""),
    ]);
}

/// C4, the wording class of Custodi Squire and Brought Back.
#[test]
fn other_cards_chosen_in_your_graveyard_come_back() {
    check(&[
        ("The Kami War // O-Kagachi Made Manifest", "recursion removal", ""),
        ("Daretti, Rocketeer Engineer", "recursion", ""),
        ("Song of Inspiration", "recursion", ""),
        ("Aberrant Mind Sorcerer", "recursion", ""),
        ("Phyrexian Grimoire", "recursion", ""),
        ("Spirit-Sister's Call", "recursion reanimate", ""),
        ("Sudden Salvation", "recursion reanimate", ""),
        ("Yomiji, Who Bars the Way", "recursion", ""),
    ]);
}

/// `removal` includes the edict; same class as Fatal Grudge and Strangling Grasp.
#[test]
fn one_sacrifice_from_one_player_is_removal() {
    check(&[
        ("Tyrant of Discord", "removal", ""),
        ("Parasitic Implant", "removal tokens", ""),
        ("Lingering Death", "removal", ""),
        ("Reality Acid", "removal", ""),
        ("Malik, Grim Manipulator", "removal tokens", ""),
    ]);
}

/// Convention 3, as Dark Confidant: a card in hand every upkeep.
#[test]
fn a_top_card_everyone_takes_is_draw() {
    check(&[("Duskmantle Seer", "draw drain", ""), ("Keen Duelist", "draw", "")]);
}

/// Convention 1: giving hexproof, shroud or indestructible to another creature is `protection`; convention 6:
/// conditional versions count.
#[test]
fn a_shield_given_to_another_creature_is_protection() {
    check(&[
        ("Celestial Armor", "protection evasion", ""),
        ("Stolen Stark Tech", "protection", ""),
        ("Bladed Battle-Fan", "protection", ""),
        ("Illvoi Light Jammer", "protection", ""),
        ("Silver Shroud Costume", "protection evasion", ""),
        ("Chani, Blade of Sietch Tabr", "protection counters", ""),
        ("Taranika, Akroan Veteran", "protection untap", ""),
        ("Built to Last", "protection", ""),
        ("Shell Shield", "protection", ""),
        ("Crumb and Get It", "protection", ""),
    ]);
}

/// stax: "taxes or restricts opponents, symmetrically or not".
#[test]
fn a_standing_cast_lock_on_one_player_is_stax() {
    check(&[("Curse of Exhaustion", "stax", ""), ("Brand of Ill Omen", "stax", "")]);
}

/// Passes today: near misses the new patterns must keep refusing. Part in Friendship puts back another card from the
/// library, so a fix of `RULE_WORDS` alone would tag it.
#[test]
fn near_misses_of_the_new_patterns() {
    check(&[
        ("Part in Friendship", "draw cheat", "reanimate"),
        ("Flame-Wreathed Phoenix", "", "recursion reanimate"),
        ("Fatigue", "", "stax"),
        ("Stormwild Capridor", "", "protection"),
        ("Obzedat, Ghost Council", "blink", ""),
    ]);
}

/// Long lines built from the openings of the new patterns stay bounded (a nested lazy repeat would run for minutes).
#[test]
fn openings_of_the_new_patterns_stay_fast() {
    let openings = [
        "each player who sacrifices and then, ",
        "each opponent chooses a creature, and then, ",
        "for each player, choose permanent. those players ",
        "whenever a creature dies, you may pay, return it ",
        "whenever a nontoken, tapped, green, creature with, ",
        "choose a creature card in your graveyard. return ",
        "separate all creature cards in graveyard. put the ",
        "votes for a card in your graveyard. return each ",
        "return at the, put at a, return at ",
        "target creature has \"when this creature dies, return ",
        "the next time a source would deal damage to target ",
        "look at the top card of your library. if it's a, you may ",
        "exiles all artifact cards from their graveyard, puts ",
        "creatures you control. they gain, those creatures ",
        "exile it, then return, exile it. if you do, ",
        "shuffle up to x cards, shuffle any number of ",
        "if a creature would die, instead, exile, if it would ",
        "each player piles sacrifice each opponent piles ",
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
    let dir = std::env::temp_dir().join(format!("cardgen-adv-roles-audit-2-long-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let meta = serde_json::json!({"schema": 1, "bulk_updated_at": "2026-12-22T10:01:56+00:00"});
    std::fs::write(dir.join("oracle.json"), serde_json::json!({"meta": meta, "cards": cards}).to_string()).unwrap();
    let long = Index::load(&dir.join("oracle.json")).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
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
