//! Adversarial review of the 2026-12-23 audit rules (commit c9d7e9292). Every row is a real card with its real Oracle text.
//! The `*_missed`-style tests fail on that commit on purpose: each row is a confirmed wrong or missing role. The clause of
//! the standard is named above each test. Roles come from the rules alone (no hand patches).

use cardgen::knowledge::{Card, Index};
use cardgen::roles::Classifier;
use std::sync::OnceLock;

const ORACLE: &str = r###"{"meta":{"schema":1,"bulk_updated_at":"2026-12-22T10:01:56+00:00"},"cards":[
{"name":"Genju of the Fens","mana_cost":"{B}","cmc":1.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant Swamp\n{2}: Until end of turn, enchanted Swamp becomes a 2/2 black Spirit creature with \"{B}: This creature gets +1/+1 until end of turn.\" It's still a land.\nWhen enchanted Swamp is put into a graveyard, you may return this card from your graveyard to your hand.","colors":["B"],"color_identity":["B"],"keywords":["Enchant"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"f6c9c0e6-b851-4ede-8d7a-190c7cfd9051","edhrec_rank":27056,"usd":"0.10","released_at":"2014-12-05","set":"gvl","rarity":"uncommon","reserved":false},
{"name":"Genju of the Spires","mana_cost":"{R}","cmc":1.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant Mountain\n{2}: Enchanted Mountain becomes a 6/1 red Spirit creature until end of turn. It's still a land.\nWhen enchanted Mountain is put into a graveyard, you may return this card from your graveyard to your hand.","colors":["R"],"color_identity":["R"],"keywords":["Enchant"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"c040882e-48ba-469e-9fc6-02e8b68dd58c","edhrec_rank":24408,"usd":"0.13","released_at":"2018-03-16","set":"a25","rarity":"uncommon","reserved":false},
{"name":"Kami of Transience","mana_cost":"{1}{G}","cmc":2.0,"type_line":"Creature — Spirit","oracle_text":"Trample\nWhenever you cast an enchantment spell, put a +1/+1 counter on this creature.\nAt the beginning of each end step, if an enchantment was put into your graveyard from the battlefield this turn, you may return this card from your graveyard to your hand.","power":"2","toughness":"2","colors":["G"],"color_identity":["G"],"keywords":["Trample"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"7baffe00-78a4-4675-9c74-29eb3882bd01","edhrec_rank":11784,"usd":"0.25","released_at":"2022-02-18","set":"neo","rarity":"rare","reserved":false},
{"name":"Unlawful Entry","mana_cost":"{1}{U}","cmc":2.0,"type_line":"Instant","oracle_text":"Target creature gets +1/+0 and gains flying until end of turn.\nWhenever you put an art sticker on a creature, you may return this card from your graveyard to your hand.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"898ee071-dd37-4a02-895d-a41b568d7eef","edhrec_rank":27441,"usd":"0.05","released_at":"2022-10-07","set":"unf","rarity":"common","reserved":false},
{"name":"Aurora Eidolon","mana_cost":"{3}{W}","cmc":4.0,"type_line":"Creature — Spirit","oracle_text":"{W}, Sacrifice this creature: Prevent the next 3 damage that would be dealt to any target this turn.\nWhenever you cast a multicolored spell, you may return this card from your graveyard to your hand.","power":"2","toughness":"2","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"4fc8a155-4eb8-4b86-8ccc-2569630d3bfa","edhrec_rank":28654,"usd":"0.21","released_at":"2006-05-05","set":"dis","rarity":"common","reserved":false},
{"name":"Verdant Eidolon","mana_cost":"{3}{G}","cmc":4.0,"type_line":"Creature — Spirit","oracle_text":"{G}, Sacrifice this creature: Add three mana of any one color.\nWhenever you cast a multicolored spell, you may return this card from your graveyard to your hand.","power":"2","toughness":"2","colors":["G"],"color_identity":["G"],"keywords":[],"produced_mana":["B","G","R","U","W"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"a3acc388-4015-42e4-88ff-b35a91134d12","edhrec_rank":24490,"usd":"0.22","released_at":"2018-12-07","set":"uma","rarity":"common","reserved":false},
{"name":"Sandstorm Eidolon","mana_cost":"{3}{R}","cmc":4.0,"type_line":"Creature — Spirit","oracle_text":"{R}, Sacrifice this creature: Target creature can't block this turn.\nWhenever you cast a multicolored spell, you may return this card from your graveyard to your hand.","power":"2","toughness":"2","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"84fe1c59-3f7b-4c1c-9bc4-78a185cfcc0c","edhrec_rank":29312,"usd":"0.21","released_at":"2006-05-05","set":"dis","rarity":"common","reserved":false},
{"name":"Aurora Phoenix","mana_cost":"{4}{R}{R}","cmc":6.0,"type_line":"Creature — Phoenix","oracle_text":"Flying\nCascade (When you cast this spell, exile cards from the top of your library until you exile a nonland card that costs less. You may cast it without paying its mana cost. Put the exiled cards on the bottom in a random order.)\nWhenever you cast a spell with cascade, return this card from your graveyard to your hand.","power":"5","toughness":"3","colors":["R"],"color_identity":["R"],"keywords":["Cascade","Flying"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"a98cc4d0-a322-4142-aee0-83f39b137616","edhrec_rank":5092,"usd":"0.37","released_at":"2022-06-10","set":"clb","rarity":"rare","reserved":false},
{"name":"Poxwalkers","mana_cost":"{2}{B}","cmc":3.0,"type_line":"Creature — Zombie","oracle_text":"Deathtouch\nCurse of the Walking Pox — Whenever you cast a spell from anywhere other than your hand, return this card from your graveyard to the battlefield tapped.","power":"3","toughness":"1","colors":["B"],"color_identity":["B"],"keywords":["Curse of the Walking Pox","Deathtouch"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"e4275202-4960-4cde-b941-27be8163ad6e","edhrec_rank":9012,"usd":"5.13","released_at":"2022-10-07","set":"40k","rarity":"rare","reserved":false},
{"name":"Evershrike","mana_cost":"{3}{W/B}{W/B}","cmc":5.0,"type_line":"Creature — Elemental Spirit","oracle_text":"Flying\nThis creature gets +2/+2 for each Aura attached to it.\n{X}{W/B}{W/B}: Return this card from your graveyard to the battlefield. You may put an Aura card with mana value X or less from your hand onto the battlefield attached to it. If you don't, exile this creature.","power":"2","toughness":"2","colors":["B","W"],"color_identity":["B","W"],"keywords":["Flying"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"9f148f1f-53c5-477d-ba91-a2415db65adf","edhrec_rank":27862,"usd":"1.03","released_at":"2008-07-25","set":"eve","rarity":"rare","reserved":false},
{"name":"Bronzehide Lion","mana_cost":"{G}{W}","cmc":2.0,"type_line":"Creature — Cat","oracle_text":"{G}{W}: This creature gains indestructible until end of turn.\nWhen this creature dies, return it to the battlefield. It's an Aura enchantment with enchant creature you control and \"{G}{W}: Enchanted creature gains indestructible until end of turn,\" and it loses all other abilities.","power":"3","toughness":"3","colors":["G","W"],"color_identity":["G","W"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"0db3b29e-e21c-4240-8e5e-959ba6bcf706","edhrec_rank":10496,"usd":"0.32","released_at":"2020-01-24","set":"thb","rarity":"rare","reserved":false},
{"name":"Accursed Witch // Infectious Curse","cmc":4.0,"type_line":"Creature — Human Shaman // Enchantment — Aura Curse","color_identity":["B"],"keywords":["Transform","Enchant"],"layout":"transform","game_changer":false,"legalities":{"commander":"legal"},"card_faces":[{"name":"Accursed Witch","mana_cost":"{3}{B}","type_line":"Creature — Human Shaman","oracle_text":"Spells your opponents cast that target this creature cost {1} less to cast.\nWhen this creature dies, return it to the battlefield transformed under your control attached to target opponent.","power":"4","toughness":"2","colors":["B"]},{"name":"Infectious Curse","mana_cost":"","type_line":"Enchantment — Aura Curse","oracle_text":"Enchant player\nSpells you cast that target enchanted player cost {1} less to cast.\nAt the beginning of enchanted player's upkeep, that player loses 1 life and you gain 1 life.","colors":["B"]}],"oracle_id":"80b07882-e144-4815-8b6f-04b3ab343d97","edhrec_rank":10949,"usd":"0.30","released_at":"2016-04-08","set":"soi","rarity":"uncommon","reserved":false},
{"name":"Vengeful Strangler // Strangling Grasp","cmc":2.0,"type_line":"Creature — Human Rogue // Enchantment — Aura","color_identity":["B"],"keywords":["Transform","Enchant"],"layout":"transform","game_changer":false,"legalities":{"commander":"legal"},"card_faces":[{"name":"Vengeful Strangler","mana_cost":"{1}{B}","type_line":"Creature — Human Rogue","oracle_text":"This creature can't block.\nWhen this creature dies, return it to the battlefield transformed under your control attached to target creature or planeswalker an opponent controls.","power":"2","toughness":"1","colors":["B"]},{"name":"Strangling Grasp","mana_cost":"","type_line":"Enchantment — Aura","oracle_text":"Enchant creature or planeswalker an opponent controls\nAt the beginning of your upkeep, enchanted permanent's controller sacrifices a nonland permanent of their choice, then that player loses 1 life.","colors":["B"]}],"oracle_id":"ffc1fe11-0ecb-4497-a266-0817c79477e9","edhrec_rank":18257,"usd":"0.23","released_at":"2021-09-24","set":"mid","rarity":"uncommon","reserved":false},
{"name":"Nadu, Winged Wisdom","mana_cost":"{1}{G}{U}","cmc":3.0,"type_line":"Legendary Creature — Bird Wizard","oracle_text":"Flying\nCreatures you control have \"Whenever this creature becomes the target of a spell or ability, reveal the top card of your library. If it's a land card, put it onto the battlefield. Otherwise, put it into your hand. This ability triggers only twice each turn.\"","power":"3","toughness":"4","colors":["G","U"],"color_identity":["G","U"],"keywords":["Flying"],"layout":"normal","game_changer":false,"legalities":{"commander":"banned"},"oracle_id":"0ff11a61-6fe3-4c70-aba8-417023a5e54e","usd":"0.49","released_at":"2024-06-14","set":"mh3","rarity":"rare","reserved":false},
{"name":"Skyward Eye Prophets","mana_cost":"{3}{G}{W}{U}","cmc":6.0,"type_line":"Creature — Human Wizard","oracle_text":"Vigilance\n{T}: Reveal the top card of your library. If it's a land card, put it onto the battlefield. Otherwise, put it into your hand.","power":"3","toughness":"3","colors":["G","U","W"],"color_identity":["G","U","W"],"keywords":["Vigilance"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"45bef776-121b-4489-9c46-f7b4fd4c3c0d","edhrec_rank":25755,"usd":"0.28","released_at":"2017-06-09","set":"cma","rarity":"uncommon","reserved":false},
{"name":"Risen Reef","mana_cost":"{1}{G}{U}","cmc":3.0,"type_line":"Creature — Elemental","oracle_text":"Whenever this creature or another Elemental you control enters, look at the top card of your library. If it's a land card, you may put it onto the battlefield tapped. If you don't put the card onto the battlefield, put it into your hand.","power":"1","toughness":"1","colors":["G","U"],"color_identity":["G","U"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"2ae71e86-4400-4a30-9077-4d57a43e7395","edhrec_rank":2180,"usd":"0.31","released_at":"2026-01-23","set":"ecc","rarity":"uncommon","reserved":false},
{"name":"Parcelbeast","mana_cost":"{2}{G}{U}","cmc":4.0,"type_line":"Creature — Elemental Beast","oracle_text":"Mutate {G}{U} (If you cast this spell for its mutate cost, put it over or under target non-Human creature you own. They mutate into the creature on top plus all abilities from under it.)\n{1}, {T}: Look at the top card of your library. If it's a land card, you may put it onto the battlefield. If you don't put the card onto the battlefield, put it into your hand.","power":"2","toughness":"4","colors":["G","U"],"color_identity":["G","U"],"keywords":["Mutate"],"layout":"mutate","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"de83b309-ac31-4a57-95e6-ccd3659e6c1f","edhrec_rank":7413,"usd":"0.27","released_at":"2020-04-24","set":"iko","rarity":"uncommon","reserved":false},
{"name":"Sorin the Mirthless","mana_cost":"{2}{B}{B}","cmc":4.0,"type_line":"Legendary Planeswalker — Sorin","oracle_text":"+1: Look at the top card of your library. You may reveal that card and put it into your hand. If you do, you lose life equal to its mana value.\n−2: Create a 2/3 black Vampire creature token with flying and lifelink.\n−7: Sorin deals 13 damage to any target. You gain 13 life.","loyalty":"4","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"fbffaf9f-40e7-4113-a037-533b733cebce","edhrec_rank":8260,"usd":"2.32","released_at":"2021-11-19","set":"vow","rarity":"mythic","reserved":false},
{"name":"Compulsive Research","mana_cost":"{2}{U}","cmc":3.0,"type_line":"Sorcery","oracle_text":"Target player draws three cards. Then that player discards two cards unless they discard a land card.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"f947808c-a1cc-41ea-9d06-e1279a0da527","edhrec_rank":4497,"usd":"0.25","released_at":"2025-04-11","set":"tdc","rarity":"common","reserved":false},
{"name":"Whirlwind Technique","mana_cost":"{4}{U}{U}","cmc":6.0,"type_line":"Instant — Lesson","oracle_text":"Target player draws two cards, then discards a card.\nAirbend up to two target creatures. (To airbend a creature, exile it. While it's exiled, its owner may cast it for {2} rather than its mana cost.)","colors":["U"],"color_identity":["U"],"keywords":["Airbend"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"a4477852-66eb-4a54-b4c1-760cbf624f82","edhrec_rank":11916,"usd":"0.35","released_at":"2025-11-21","set":"tle","rarity":"uncommon","reserved":false},
{"name":"Dust of Moments","mana_cost":"{2}{W}","cmc":3.0,"type_line":"Instant","oracle_text":"Choose one —\n• Remove two time counters from each permanent and each suspended card.\n• Put two time counters on each permanent with a time counter on it and each suspended card.","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"41ccd197-aaec-45cb-9e8f-919c0fb54bb0","edhrec_rank":16906,"usd":"0.31","released_at":"2007-05-04","set":"fut","rarity":"uncommon","reserved":false},
{"name":"Nalia de'Arnise","mana_cost":"{1}{W}{B}","cmc":3.0,"type_line":"Legendary Creature — Human Rogue","oracle_text":"You may look at the top card of your library any time.\nYou may cast Cleric, Rogue, Warrior, and Wizard spells from the top of your library.\nAt the beginning of combat on your turn, if you have a full party, put a +1/+1 counter on each creature you control and those creatures gain deathtouch until end of turn.","power":"3","toughness":"3","colors":["B","W"],"color_identity":["B","W"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"1bf6248c-658c-4540-8bee-81af79d349be","edhrec_rank":8553,"usd":"1.01","released_at":"2022-06-10","set":"clb","rarity":"mythic","reserved":false},
{"name":"The One Ring","mana_cost":"{4}","cmc":4.0,"type_line":"Legendary Artifact","oracle_text":"Indestructible\nWhen The One Ring enters, if you cast it, you gain protection from everything until your next turn.\nAt the beginning of your upkeep, you lose 1 life for each burden counter on The One Ring.\n{T}: Put a burden counter on The One Ring, then draw a card for each burden counter on The One Ring.","colors":[],"color_identity":[],"keywords":["Indestructible"],"layout":"normal","game_changer":true,"legalities":{"commander":"legal"},"oracle_id":"3aa83ed2-f48b-4ce6-a614-2c54ddf50538","edhrec_rank":99,"usd":"115.79","released_at":"2023-06-23","set":"ltr","rarity":"mythic","reserved":false},
{"name":"The Stasis Coffin","mana_cost":"{3}","cmc":3.0,"type_line":"Legendary Artifact","oracle_text":"{2}, {T}, Exile The Stasis Coffin: You gain protection from everything until your next turn.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"a46bfaf5-e631-4603-850a-f0074395b2f5","edhrec_rank":6539,"usd":"0.56","released_at":"2022-11-18","set":"bro","rarity":"rare","reserved":false},
{"name":"Seht's Tiger","mana_cost":"{2}{W}{W}","cmc":4.0,"type_line":"Creature — Cat","oracle_text":"Flash (You may cast this spell any time you could cast an instant.)\nWhen this creature enters, you gain protection from the color of your choice until end of turn. (You can't be targeted, dealt damage, or enchanted by anything of the chosen color.)","power":"3","toughness":"3","colors":["W"],"color_identity":["W"],"keywords":["Flash"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"7d71a78d-fda8-424d-b343-b901a0df3acf","edhrec_rank":14732,"usd":"0.45","released_at":"2017-08-25","set":"c17","rarity":"rare","reserved":false},
{"name":"Noble Heritage","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Legendary Enchantment — Background","oracle_text":"Commander creatures you own have \"When this creature enters and at the beginning of your upkeep, each player may put two +1/+1 counters on a creature they control. For each opponent who does, you gain protection from that player until your next turn.\" (You can't be targeted, dealt damage, or enchanted by anything controlled by that player.)","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"2e342aa3-2590-4b59-852a-9adb31bafe5c","edhrec_rank":4008,"usd":"0.40","released_at":"2022-06-10","set":"clb","rarity":"rare","reserved":false},
{"name":"Join Shields","mana_cost":"{3}{G}{W}","cmc":5.0,"type_line":"Instant","oracle_text":"Untap all creatures you control. They gain hexproof and indestructible until end of turn. (They can't be the targets of spells or abilities your opponents control. Damage and effects that say \"destroy\" don't destroy them.)","colors":["G","W"],"color_identity":["G","W"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"1102524d-7287-496f-a18a-5fdae6d4c271","edhrec_rank":16376,"usd":"0.22","released_at":"2018-10-05","set":"grn","rarity":"uncommon","reserved":false},
{"name":"Blessed Sanctuary","mana_cost":"{3}{W}{W}","cmc":5.0,"type_line":"Enchantment","oracle_text":"Prevent all noncombat damage that would be dealt to you and creatures you control.\nWhenever a nontoken creature you control enters, create a 2/2 white Unicorn creature token.","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"1b70d7fa-ba2c-4945-b8fd-23623b88c036","edhrec_rank":6170,"usd":"3.49","released_at":"2020-07-17","set":"jmp","rarity":"rare","reserved":false},
{"name":"Mark of Asylum","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Enchantment","oracle_text":"Prevent all noncombat damage that would be dealt to creatures you control.","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"d4327e06-ee89-459c-a43a-dc064e198fef","edhrec_rank":17147,"usd":"1.50","released_at":"2009-02-06","set":"con","rarity":"rare","reserved":false},
{"name":"Purity","mana_cost":"{3}{W}{W}{W}","cmc":6.0,"type_line":"Creature — Elemental Incarnation","oracle_text":"Flying\nIf noncombat damage would be dealt to you, prevent that damage. You gain life equal to the damage prevented this way.\nWhen Purity is put into a graveyard from anywhere, shuffle it into its owner's library.","power":"6","toughness":"6","colors":["W"],"color_identity":["W"],"keywords":["Flying"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"23ef92b0-2298-4e8d-bf64-46d096c84a9d","edhrec_rank":16579,"usd":"2.98","released_at":"2007-10-12","set":"lrw","rarity":"rare","reserved":false},
{"name":"Vigor","mana_cost":"{3}{G}{G}{G}","cmc":6.0,"type_line":"Creature — Elemental Incarnation","oracle_text":"Trample\nIf damage would be dealt to another creature you control, prevent that damage. Put a +1/+1 counter on that creature for each 1 damage prevented this way.\nWhen Vigor is put into a graveyard from anywhere, shuffle it into its owner's library.","power":"6","toughness":"6","colors":["G"],"color_identity":["G"],"keywords":["Trample"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"70787d8b-0a40-43ea-837a-9617dc13e7e5","edhrec_rank":1310,"usd":"11.23","released_at":"2018-06-08","set":"bbd","rarity":"rare","reserved":false},
{"name":"Immortal Coil","mana_cost":"{2}{B}{B}","cmc":4.0,"type_line":"Artifact","oracle_text":"{T}, Exile two cards from your graveyard: Draw a card.\nIf damage would be dealt to you, prevent that damage. Exile a card from your graveyard for each 1 damage prevented this way.\nWhen there are no cards in your graveyard, you lose the game.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"c85fc672-12d8-4ab0-b18d-ccd590ac063c","edhrec_rank":14962,"usd":"0.55","released_at":"2008-10-03","set":"ala","rarity":"rare","reserved":false},
{"name":"Basri Ket","mana_cost":"{1}{W}{W}","cmc":3.0,"type_line":"Legendary Planeswalker — Basri","oracle_text":"+1: Put a +1/+1 counter on up to one target creature. It gains indestructible until end of turn.\n−2: Whenever one or more nontoken creatures attack this turn, create that many 1/1 white Soldier creature tokens that are tapped and attacking.\n−6: You get an emblem with \"At the beginning of combat on your turn, create a 1/1 white Soldier creature token, then put a +1/+1 counter on each creature you control.\"","loyalty":"3","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"497d7ab8-07f1-4c8a-a45a-52b9a4d9400f","edhrec_rank":7285,"usd":"2.14","released_at":"2020-07-03","set":"m21","rarity":"mythic","reserved":false},
{"name":"Scuttling Sentinel","mana_cost":"{1}{G/U}{G/U}","cmc":3.0,"type_line":"Creature — Crab Elf","oracle_text":"Flash\nVigilance\nWhen this creature enters, put a +1/+1 counter on another target creature you control. Until end of turn, that creature becomes a blue Crab in addition to its other types and gains hexproof. (It can't be the target of spells or abilities your opponents control.)","power":"3","toughness":"2","colors":["G","U"],"color_identity":["G","U"],"keywords":["Vigilance","Flash"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"a9f1802b-f2a0-4902-acc2-e21c14960e4c","edhrec_rank":18339,"usd":"0.27","released_at":"2024-02-23","set":"clu","rarity":"uncommon","reserved":false},
{"name":"Fateshaper Aspirant","mana_cost":"{4}{W}","cmc":5.0,"type_line":"Creature — Rhino Cleric","oracle_text":"When this creature enters, choose one —\n• Return target legendary card from your graveyard to your hand.\n• Put a +1/+1 counter on target creature. It gains vigilance and indestructible until end of turn. (Damage and effects that say \"destroy\" don't destroy it.)","power":"3","toughness":"4","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"bb3996b6-b68d-4ea1-b3dd-1600f8da2f1c","edhrec_rank":24343,"usd":"0.07","released_at":"2026-10-02","set":"fra","rarity":"common","reserved":false},
{"name":"Stasis","mana_cost":"{1}{U}","cmc":2.0,"type_line":"Enchantment","oracle_text":"Players skip their untap steps.\nAt the beginning of your upkeep, sacrifice this enchantment unless you pay {U}.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"a8cf1379-0195-4e11-b994-481ef1284245","edhrec_rank":7924,"released_at":"2011-01-10","set":"me4","rarity":"rare","reserved":false},
{"name":"City of Solitude","mana_cost":"{2}{G}","cmc":3.0,"type_line":"Enchantment","oracle_text":"Players can cast spells and activate abilities only during their own turns.","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"671458ac-7441-4332-9e59-a42ec8b62f31","edhrec_rank":13329,"usd":"22.84","released_at":"1997-02-03","set":"vis","rarity":"rare","reserved":true},
{"name":"Dosan the Falling Leaf","mana_cost":"{1}{G}{G}","cmc":3.0,"type_line":"Legendary Creature — Human Monk","oracle_text":"Players can cast spells only during their own turns.","power":"2","toughness":"2","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"70e4025f-41de-4b47-a590-3c922dc1e209","edhrec_rank":6271,"usd":"22.36","released_at":"2004-10-01","set":"chk","rarity":"rare","reserved":false},
{"name":"Phyrexian Revoker","mana_cost":"{2}","cmc":2.0,"type_line":"Artifact Creature — Phyrexian Horror","oracle_text":"As this creature enters, choose a nonland card name.\nActivated abilities of sources with the chosen name can't be activated.","power":"2","toughness":"1","colors":[],"color_identity":[],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"786b3657-b595-4b38-83f2-d40915e51e2b","edhrec_rank":5648,"usd":"0.36","released_at":"2022-06-10","set":"clb","rarity":"rare","reserved":false},
{"name":"Sorcerous Spyglass","mana_cost":"{2}","cmc":2.0,"type_line":"Artifact","oracle_text":"As this artifact enters, look at an opponent's hand, then choose any card name.\nActivated abilities of sources with the chosen name can't be activated unless they're mana abilities.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"b2187f45-80ae-4ac4-9f83-5eb7a00978e2","edhrec_rank":16746,"usd":"0.13","released_at":"2024-11-15","set":"fdn","rarity":"uncommon","reserved":false},
{"name":"Kill Switch","mana_cost":"{3}","cmc":3.0,"type_line":"Artifact","oracle_text":"{2}, {T}: Tap all other artifacts. They don't untap during their controllers' untap steps for as long as this artifact remains tapped.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"0cd5eef6-6830-4c6d-8578-2726900c39a5","edhrec_rank":17085,"usd":"3.72","released_at":"2000-02-14","set":"nem","rarity":"rare","reserved":false},
{"name":"Sands of Time","mana_cost":"{4}","cmc":4.0,"type_line":"Artifact","oracle_text":"Each player skips their untap step.\nAt the beginning of each player's upkeep, that player simultaneously untaps each tapped artifact, creature, and land they control and taps each untapped artifact, creature, and land they control.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"c8f69b48-a3b2-4324-852d-11fad19d6432","edhrec_rank":21723,"usd":"4.13","released_at":"1997-02-03","set":"vis","rarity":"rare","reserved":true},
{"name":"Archfiend of Depravity","mana_cost":"{3}{B}{B}","cmc":5.0,"type_line":"Creature — Demon","oracle_text":"Flying\nAt the beginning of each opponent's end step, that player chooses up to two creatures they control, then sacrifices the rest.","power":"5","toughness":"4","colors":["B"],"color_identity":["B"],"keywords":["Flying"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"af247e2f-b271-4f5b-ab98-4579d2c17c21","edhrec_rank":1561,"usd":"2.94","released_at":"2017-06-16","set":"e01","rarity":"rare","reserved":false},
{"name":"Whims of the Fates","mana_cost":"{5}{R}","cmc":6.0,"type_line":"Sorcery","oracle_text":"Starting with you, each player separates all permanents they control into three piles. Then each player chooses one of their piles at random and sacrifices those permanents. (Piles can be empty.)","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"7d359434-eb1b-478e-a745-10e2c564d89f","edhrec_rank":14275,"usd":"0.28","released_at":"2016-11-11","set":"c16","rarity":"rare","reserved":false},
{"name":"Fatal Grudge","mana_cost":"{B}{R}","cmc":2.0,"type_line":"Sorcery","oracle_text":"As an additional cost to cast this spell, sacrifice a nonland permanent.\nEach opponent chooses a permanent they control that shares a card type with the sacrificed permanent and sacrifices it.\nDraw a card.","colors":["B","R"],"color_identity":["B","R"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"37114872-9804-4ee8-a443-21ea6eaddb0c","edhrec_rank":12622,"usd":"0.17","released_at":"2022-04-29","set":"snc","rarity":"uncommon","reserved":false},
{"name":"Papalymo Totolymo","mana_cost":"{W}{B}","cmc":2.0,"type_line":"Legendary Creature — Dwarf Wizard","oracle_text":"Whenever you cast a noncreature spell, Papalymo Totolymo deals 1 damage to each opponent and you gain 1 life.\n{4}, {T}, Sacrifice Papalymo Totolymo: Each opponent who lost life this turn sacrifices a creature with the greatest power among creatures they control.","power":"1","toughness":"2","colors":["B","W"],"color_identity":["B","W"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"334e83cd-b513-4bd4-89a2-86875667e6c4","edhrec_rank":3735,"usd":"0.32","released_at":"2025-06-13","set":"fic","rarity":"rare","reserved":false},
{"name":"Rankle, Pitiless Trickster","mana_cost":"{1}{B}{B}","cmc":3.0,"type_line":"Legendary Creature — Faerie Rogue","oracle_text":"Flying\nRankle has lifelink and haste as long as an opponent controls no creatures.\nWhen Rankle enters, you may pay 1 life. When you do, each player discards a card and sacrifices a creature of their choice.\nWhenever a player discards a card, Rankle perpetually gets +1/+0.","power":"1","toughness":"3","colors":["B"],"color_identity":["B"],"keywords":["Flying"],"layout":"normal","game_changer":false,"legalities":{"commander":"not_legal"},"oracle_id":"0546d1fb-2427-4b00-9a56-258a979dccd8","released_at":"2024-05-07","set":"yotj","rarity":"mythic","reserved":false},
{"name":"Desolation","mana_cost":"{1}{B}{B}","cmc":3.0,"type_line":"Enchantment","oracle_text":"At the beginning of each end step, each player who tapped a land for mana this turn sacrifices a land of their choice. This enchantment deals 2 damage to each player who sacrificed a Plains this way.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"a80c3af8-470e-4e95-9579-cfdf18fbdbfa","edhrec_rank":16020,"usd":"2.07","released_at":"1997-02-03","set":"vis","rarity":"uncommon","reserved":false},
{"name":"Nine Lives","mana_cost":"{1}{W}{W}","cmc":3.0,"type_line":"Enchantment","oracle_text":"Hexproof\nIf a source would deal damage to you, prevent that damage and put an incarnation counter on this enchantment.\nWhen there are nine or more incarnation counters on this enchantment, exile it.\nWhen this enchantment leaves the battlefield, you lose the game.","colors":["W"],"color_identity":["W"],"keywords":["Hexproof"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"236e1f57-7ef5-455a-82a6-8ff6b85d8849","edhrec_rank":6326,"usd":"0.54","released_at":"2020-07-03","set":"m21","rarity":"rare","reserved":false},
{"name":"Dark Maze","mana_cost":"{4}{U}","cmc":5.0,"type_line":"Creature — Wall","oracle_text":"Defender (This creature can't attack.)\n{0}: This creature can attack this turn as though it didn't have defender. Exile it at the beginning of the next end step.","power":"4","toughness":"5","colors":["U"],"color_identity":["U"],"keywords":["Defender"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"44c65424-9c44-4bd8-9022-7ef5bb5b898e","edhrec_rank":31072,"usd":"0.10","released_at":"1997-03-24","set":"5ed","rarity":"common","reserved":false},
{"name":"Cosmic Sovereign","mana_cost":"{3}{R}{R}","cmc":5.0,"type_line":"Creature — Dragon","oracle_text":"Flying, Haste\n{R}: This creature gets +1/+0 until end of turn.\nAt the beginning of combat on your turn, conjure a random creature card with mana value X onto the battlefield, where X is this creature's power. That creature gains haste. Exile it at the beginning of the next end step.","power":"3","toughness":"4","colors":["R"],"color_identity":["R"],"keywords":["Flying","Haste","Conjure"],"layout":"normal","game_changer":false,"legalities":{"commander":"not_legal"},"oracle_id":"eb3fe794-b763-4121-b165-25e33f316ec6","released_at":"2025-08-19","set":"yeoe","rarity":"mythic","reserved":false},
{"name":"Zirilan of the Claw","mana_cost":"{3}{R}{R}","cmc":5.0,"type_line":"Legendary Creature — Lizard Shaman","oracle_text":"{1}{R}{R}, {T}: Search your library for a Dragon permanent card, put that card onto the battlefield, then shuffle. That Dragon gains haste until end of turn. Exile it at the beginning of the next end step.","power":"3","toughness":"4","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"3aeb28ac-8ed2-4a90-a631-d84361ac6acc","edhrec_rank":18911,"usd":"10.72","released_at":"1996-10-08","set":"mir","rarity":"rare","reserved":true},
{"name":"Moira and Teshar","mana_cost":"{3}{W}{B}","cmc":5.0,"type_line":"Legendary Creature — Phyrexian Spirit Bird","oracle_text":"Flying\nWhenever you cast a historic spell, return target nonland permanent card from your graveyard to the battlefield. It gains haste. Exile it at the beginning of the next end step. If it would leave the battlefield, exile it instead of putting it anywhere else. (Artifacts, legendaries, and Sagas are historic.)","power":"4","toughness":"5","colors":["B","W"],"color_identity":["B","W"],"keywords":["Flying"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"445ad01c-c899-424d-8666-ee7bb2a6e535","edhrec_rank":16427,"usd":"0.31","released_at":"2023-04-21","set":"moc","rarity":"mythic","reserved":false},
{"name":"Liesa, Forgotten Archangel","mana_cost":"{2}{W}{W}{B}","cmc":5.0,"type_line":"Legendary Creature — Angel","oracle_text":"Flying, lifelink\nWhenever another nontoken creature you control dies, return that card to its owner's hand at the beginning of the next end step.\nIf a creature an opponent controls would die, exile it instead.","power":"4","toughness":"5","colors":["B","W"],"color_identity":["B","W"],"keywords":["Flying","Lifelink"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"efcaadbe-24e3-4dfc-b08c-a910f003d427","edhrec_rank":2150,"usd":"2.02","released_at":"2025-01-24","set":"inr","rarity":"rare","reserved":false},
{"name":"Scrap Mastery","mana_cost":"{3}{R}{R}","cmc":5.0,"type_line":"Sorcery","oracle_text":"Each player exiles all artifact cards from their graveyard, then sacrifices all artifacts they control, then puts all cards they exiled this way onto the battlefield.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"62dac700-49f7-4745-af67-37d2a81dcebc","edhrec_rank":7184,"usd":"5.04","released_at":"2018-06-08","set":"cm2","rarity":"rare","reserved":false},
{"name":"Meathook Massacre II","mana_cost":"{X}{X}{B}{B}{B}{B}","cmc":4.0,"type_line":"Legendary Enchantment","oracle_text":"When Meathook Massacre II enters, each player sacrifices X creatures of their choice.\nWhenever a creature you control dies, you may pay 3 life. If you do, return that card under your control with a finality counter on it.\nWhenever a creature an opponent controls dies, they may pay 3 life. If they don't, return that card under your control with a finality counter on it.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"68957dca-df5c-4051-af22-407cb7e47200","edhrec_rank":3442,"usd":"2.66","released_at":"2024-09-27","set":"dsk","rarity":"mythic","reserved":false},
{"name":"The Bath Song","mana_cost":"{3}{U}","cmc":4.0,"type_line":"Enchantment — Saga","oracle_text":"(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI, II — Draw two cards, then discard a card.\nIII — Shuffle any number of target cards from your graveyard into your library. Add {U}{U}.","colors":["U"],"color_identity":["U"],"keywords":[],"produced_mana":["U"],"layout":"saga","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"bc475376-54eb-4846-9cfc-5fa2e7908905","edhrec_rank":5071,"usd":"0.30","released_at":"2023-06-23","set":"ltr","rarity":"uncommon","reserved":false},
{"name":"Slimefoot and Squee","mana_cost":"{B}{R}{G}","cmc":3.0,"type_line":"Legendary Creature — Fungus Goblin","oracle_text":"Whenever Slimefoot and Squee enters or attacks, create a 1/1 green Saproling creature token.\n{1}{B}{R}{G}, Sacrifice a Saproling: Return this card and up to one other target creature card from your graveyard to the battlefield. Activate only as a sorcery.","power":"3","toughness":"3","colors":["B","G","R"],"color_identity":["B","G","R"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"5a6f4181-f5ad-4ecf-9566-e52870af14d0","edhrec_rank":9115,"usd":"3.74","released_at":"2023-04-21","set":"moc","rarity":"mythic","reserved":false},
{"name":"Marchesa, the Black Rose","mana_cost":"{1}{U}{B}{R}","cmc":4.0,"type_line":"Legendary Creature — Human Wizard","oracle_text":"Dethrone (Whenever this creature attacks the player with the most life or tied for most life, put a +1/+1 counter on it.)\nOther creatures you control have dethrone.\nWhenever a creature you control with a +1/+1 counter on it dies, return that card to the battlefield under your control at the beginning of the next end step.","power":"3","toughness":"3","colors":["B","R","U"],"color_identity":["B","R","U"],"keywords":["Dethrone"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"17a59d3d-9e01-48cd-bb4a-3eaaa077751c","edhrec_rank":5006,"usd":"2.25","released_at":"2022-07-08","set":"2x2","rarity":"rare","reserved":false},
{"name":"Ares, God of War","mana_cost":"{1}{B}{R}","cmc":3.0,"type_line":"Legendary Creature — God Warrior Villain","oracle_text":"Ares attacks each combat if able.\nWhenever an attacking creature you control dies, return that card to its owner's hand.","power":"4","toughness":"3","colors":["B","R"],"color_identity":["B","R"],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"8a09d4a2-4796-4a15-ab75-a3a0b717f62d","edhrec_rank":9149,"usd":"0.32","released_at":"2026-06-26","set":"msh","rarity":"rare","reserved":false},
{"name":"Athreos, God of Passage","mana_cost":"{1}{W}{B}","cmc":3.0,"type_line":"Legendary Enchantment Creature — God","oracle_text":"Indestructible\nAs long as your devotion to white and black is less than seven, Athreos isn't a creature.\nWhenever another creature you own dies, return it to your hand unless target opponent pays 3 life.","power":"5","toughness":"4","colors":["B","W"],"color_identity":["B","W"],"keywords":["Indestructible"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"af206aed-1f58-4f5a-ba42-0e0d1f282940","edhrec_rank":3115,"usd":"13.17","released_at":"2014-05-02","set":"jou","rarity":"mythic","reserved":false},
{"name":"The Rise of Sozin // Fire Lord Sozin","cmc":6.0,"type_line":"Enchantment — Saga // Legendary Creature — Human Noble","color_identity":["B"],"keywords":["Transform","Firebending","Menace"],"produced_mana":["R"],"layout":"transform","game_changer":false,"legalities":{"commander":"legal"},"card_faces":[{"name":"The Rise of Sozin","mana_cost":"{4}{B}{B}","type_line":"Enchantment — Saga","oracle_text":"(As this Saga enters and after your draw step, add a lore counter.)\nI — Destroy all creatures.\nII — Choose a card name. Search target opponent's graveyard, hand, and library for up to four cards with that name and exile them. Then that player shuffles.\nIII — Exile this Saga, then return it to the battlefield transformed under your control.","colors":["B"]},{"name":"Fire Lord Sozin","mana_cost":"","type_line":"Legendary Creature — Human Noble","oracle_text":"Menace, firebending 3 (Whenever this creature attacks, add {R}{R}{R}. This mana lasts until end of combat.)\nWhenever Fire Lord Sozin deals combat damage to a player, you may pay {X}. When you do, put any number of target creature cards with total mana value X or less from that player's graveyard onto the battlefield under your control.","power":"5","toughness":"5","colors":["B"]}],"oracle_id":"9b0b217d-cc9d-4187-89cb-f13160ed2983","edhrec_rank":6338,"usd":"1.52","released_at":"2025-11-21","set":"tla","rarity":"mythic","reserved":false},
{"name":"The Legend of Kyoshi // Avatar Kyoshi","cmc":6.0,"type_line":"Enchantment — Saga // Legendary Creature — Avatar","color_identity":["G"],"keywords":["Transform","Earthbend"],"produced_mana":["B","G","R","U","W"],"layout":"transform","game_changer":false,"legalities":{"commander":"legal"},"card_faces":[{"name":"The Legend of Kyoshi","mana_cost":"{4}{G}{G}","type_line":"Enchantment — Saga","oracle_text":"(As this Saga enters and after your draw step, add a lore counter.)\nI — Draw cards equal to the greatest power among creatures you control.\nII — Earthbend X, where X is the number of cards in your hand. That land becomes an Island in addition to its other types.\nIII — Exile this Saga, then return it to the battlefield transformed under your control.","colors":["G"]},{"name":"Avatar Kyoshi","mana_cost":"","type_line":"Legendary Creature — Avatar","oracle_text":"Lands you control have trample and hexproof.\n{T}: Add X mana of any one color, where X is the greatest power among creatures you control.","power":"5","toughness":"4","colors":[]}],"oracle_id":"e41e8754-028c-4399-b530-de9e134d04b0","edhrec_rank":2822,"usd":"5.83","released_at":"2025-11-21","set":"tla","rarity":"mythic","reserved":false},
{"name":"Darkstar Augur","mana_cost":"{2}{B}","cmc":3.0,"type_line":"Creature — Bat Warlock","oracle_text":"Offspring {B} (You may pay an additional {B} as you cast this spell. If you do, when this creature enters, create a 1/1 token copy of it.)\nFlying\nAt the beginning of your upkeep, reveal the top card of your library and put that card into your hand. You lose life equal to its mana value.","power":"2","toughness":"3","colors":["B"],"color_identity":["B"],"keywords":["Flying","Offspring"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"67d2a021-a042-4e5f-b6e4-39cb35514794","edhrec_rank":3194,"usd":"0.48","released_at":"2024-08-02","set":"blb","rarity":"rare","reserved":false},
{"name":"Puppeteer Clique","mana_cost":"{3}{B}{B}","cmc":5.0,"type_line":"Creature — Faerie Wizard","oracle_text":"Flying\nWhen this creature enters, put target creature card from an opponent's graveyard onto the battlefield under your control. It gains haste. At the beginning of your next end step, exile it.\nPersist (When this creature dies, if it had no -1/-1 counters on it, return it to the battlefield under its owner's control with a -1/-1 counter on it.)","power":"3","toughness":"2","colors":["B"],"color_identity":["B"],"keywords":["Flying","Persist"],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"00e0b103-892c-49b3-836d-867fff197bbd","edhrec_rank":2639,"usd":"0.34","released_at":"2026-01-23","set":"ecc","rarity":"rare","reserved":false},
{"name":"Epochrasite","mana_cost":"{2}","cmc":2.0,"type_line":"Artifact Creature — Construct","oracle_text":"This creature enters with three +1/+1 counters on it if you didn't cast it from your hand.\nWhen this creature dies, exile it with three time counters on it and it gains suspend. (At the beginning of its owner's upkeep, they remove a time counter. When the last is removed, they may cast this card without paying its mana cost. It has haste.)","power":"1","toughness":"1","colors":[],"color_identity":[],"keywords":[],"layout":"normal","game_changer":false,"legalities":{"commander":"legal"},"oracle_id":"54e2d2ff-51d2-48a5-ab2e-7d9de8c78b7e","edhrec_rank":15702,"usd":"0.33","released_at":"2018-06-08","set":"cm2","rarity":"rare","reserved":false}
]}"###;

fn index() -> &'static Index {
    static INDEX: OnceLock<Index> = OnceLock::new();
    INDEX.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("cardgen-adv-roles-audit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("oracle.json"), ORACLE).unwrap();
        let index = Index::load(&dir.join("oracle.json")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        index
    })
}

fn roles_of(name: &str) -> Vec<String> {
    let index = index();
    let hits: Vec<usize> = (0..index.cards.len()).filter(|&i| index.cards[i].raw.name == name).collect();
    assert_eq!(hits.len(), 1, "{name}: one card expected");
    Classifier::new().unwrap().classify(&index.cards[hits[0]]).unwrap().roles
}

/// `(card, roles it must have, roles it must not have)`; every wrong row is listed, not only the first.
fn check(rows: &[(&str, &str, &str)]) {
    let mut wrong = Vec::new();
    for (name, has, not) in rows {
        let roles = roles_of(name);
        for role in has.split_whitespace().filter(|r| !roles.iter().any(|x| x == r)) {
            wrong.push(format!("{name}: lacks {role} (roles {roles:?})"));
        }
        for role in not.split_whitespace().filter(|r| roles.iter().any(|x| x == r)) {
            wrong.push(format!("{name}: has {role} (roles {roles:?})"));
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// JD rulings 1 and 2.
#[test]
fn self_return_reads_the_put_into_a_graveyard_clause() {
    check(&[
        ("Genju of the Fens", "", "recursion"),
        ("Genju of the Spires", "", "recursion"),
        ("Kami of Transience", "counters", "recursion"),
        ("Unlawful Entry", "", "recursion"),
    ]);
}

/// JD rulings 1 and 2.
#[test]
fn self_return_after_whenever_you_cast() {
    check(&[
        ("Aurora Eidolon", "protection", "recursion"),
        ("Verdant Eidolon", "ramp", "recursion"),
        ("Sandstorm Eidolon", "", "recursion"),
        ("Aurora Phoenix", "draw", "recursion"),
        ("Poxwalkers", "", "recursion"),
    ]);
}

/// JD ruling 2.
#[test]
fn self_return_to_the_battlefield() {
    check(&[
        ("Evershrike", "cheat", "recursion"),
        ("Bronzehide Lion", "", "reanimate"),
        ("Accursed Witch // Infectious Curse", "", "reanimate"),
        ("Vengeful Strangler // Strangling Grasp", "", "reanimate"),
    ]);
}

/// Conv 3, C19.
#[test]
fn forced_top_card_that_always_nets_a_card_is_draw() {
    check(&[
        ("Nadu, Winged Wisdom", "draw ramp", ""),
        ("Skyward Eye Prophets", "draw ramp", ""),
        ("Risen Reef", "draw ramp", ""),
        ("Parcelbeast", "draw ramp", ""),
        ("Sorin the Mirthless", "draw tokens", ""),
    ]);
}

/// JD ruling 11.
#[test]
fn ruling_11_target_player_draws_and_discards() {
    check(&[("Compulsive Research", "selection", "draw"), ("Whirlwind Technique", "selection removal", "draw")]);
}

/// Conv 4.
#[test]
fn time_counters_are_bookkeeping() {
    check(&[("Dust of Moments", "", "counters")]);
}

/// Conv C2, C3.
#[test]
fn counter_on_each_creature_plus_deathtouch_is_anthem() {
    check(&[("Nalia de'Arnise", "anthem counters draw", "")]);
}

/// Conv 1.
#[test]
fn player_protection_from_everything() {
    check(&[
        ("The One Ring", "protection draw", ""),
        ("The Stasis Coffin", "protection", ""),
        ("Seht's Tiger", "protection", ""),
        ("Noble Heritage", "protection", ""),
        ("Join Shields", "protection untap", ""),
    ]);
}

/// Protection role definition.
#[test]
fn standing_prevention_shields() {
    check(&[
        ("Blessed Sanctuary", "protection", ""),
        ("Mark of Asylum", "protection", ""),
        ("Purity", "protection", ""),
        ("Vigor", "protection", ""),
        ("Immortal Coil", "protection", ""),
    ]);
}

/// Conv 1.
#[test]
fn counter_then_shield_on_a_permanent() {
    check(&[
        ("Basri Ket", "protection", ""),
        ("Scuttling Sentinel", "protection", ""),
        ("Fateshaper Aspirant", "protection", ""),
    ]);
}

/// Stax role definition.
#[test]
fn standing_locks_still_missed() {
    check(&[
        ("Stasis", "stax", ""),
        ("City of Solitude", "stax", ""),
        ("Dosan the Falling Leaf", "stax", ""),
        ("Phyrexian Revoker", "stax", ""),
        ("Sorcerous Spyglass", "stax", ""),
        ("Kill Switch", "stax", ""),
        ("Sands of Time", "stax", ""),
    ]);
}

/// JD ruling 8.
#[test]
fn ruling_8_sacrifices_the_rest() {
    check(&[("Archfiend of Depravity", "wipe", "removal"), ("Whims of the Fates", "wipe", "")]);
}

/// JD ruling 8.
#[test]
fn ruling_8_single_edicts_missed() {
    check(&[
        ("Fatal Grudge", "removal", ""),
        ("Papalymo Totolymo", "removal", ""),
        ("Rankle, Pitiless Trickster", "removal", ""),
        ("Desolation", "removal", ""),
    ]);
}

/// Audit class 6.
#[test]
fn own_exile_is_not_removal() {
    check(&[
        ("Nine Lives", "protection", "removal"),
        ("Dark Maze", "", "removal"),
        ("Cosmic Sovereign", "", "removal"),
        ("Zirilan of the Claw", "tutor cheat", "removal"),
        ("Moira and Teshar", "", "removal"),
        ("Liesa, Forgotten Archangel", "recursion", "removal"),
    ]);
}

/// Conv C4.
#[test]
fn graveyard_returns_missed() {
    check(&[
        ("Scrap Mastery", "wipe recursion", ""),
        ("Meathook Massacre II", "wipe reanimate", ""),
        ("The Bath Song", "recursion", ""),
        ("Slimefoot and Squee", "reanimate", ""),
        ("Marchesa, the Black Rose", "reanimate", ""),
        ("Ares, God of War", "recursion", ""),
        ("Athreos, God of Passage", "recursion", ""),
    ]);
}

/// Four-role cap.
#[test]
fn four_role_cap_drops_the_main_ability() {
    check(&[
        ("The Rise of Sozin // Fire Lord Sozin", "reanimate", ""),
        ("The Legend of Kyoshi // Avatar Kyoshi", "ramp", ""),
    ]);
}

/// Passes: the rules alone give what the three removed patches gave (doubt i).
#[test]
fn removed_hand_patches_keep_their_roles() {
    check(&[
        ("Darkstar Augur", "draw", "selection"),
        ("Puppeteer Clique", "reanimate", "recursion removal"),
        ("Epochrasite", "", "recursion reanimate removal"),
    ]);
}

/// Passes: long lines built from the new patterns' own openings finish quickly and raise no regex limit error.
#[test]
fn long_repetitive_text_classifies_quickly() {
    let unit = [
        "Each player sacrifices a nontoken creature of their choice they control with ",
        "Whenever a creature you control dies, choose target creature card in ",
        "Shuffle your hand and all cards from your graveyard and ",
        "Creatures you control with counters on them gain ",
        "Sacrifice a Treasure, a Clue, a Food, a Blood, ",
        "Draw two cards, then discard two cards or ",
        "Return this card and another card from your graveyard at ",
        "Put a +1/+1 counter on each creature you control with ",
    ];
    let record: serde_json::Value = serde_json::from_str::<serde_json::Value>(ORACLE).unwrap()["cards"][0].clone();
    for part in unit {
        for text in [part.repeat(300), format!("{}.", part.repeat(300)), format!("{}.\n", part.trim_end()).repeat(300)]
        {
            let mut record = record.clone();
            record["oracle_text"] = text.into();
            let card = Card::new(serde_json::from_value(record).unwrap());
            let start = std::time::Instant::now();
            Classifier::new().unwrap().classify(&card).unwrap();
            assert!(start.elapsed().as_secs() < 20, "{part}: {:?}", start.elapsed());
            println!("{:?} {part}", start.elapsed());
        }
    }
}
