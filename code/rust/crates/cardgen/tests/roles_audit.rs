//! The blind audit of 2026-12-23 (firm errors, by class) and JD's 14 rulings of the same day: each with the audit
//! cards and near misses that must not change. Real Oracle text, so no network and no catalog is needed. Roles are the
//! rules' own (no hand patch or override).
use cardgen::knowledge::Index;
use cardgen::roles::Classifier;
use std::sync::OnceLock;

const ORACLE: &str = r###"{"meta":{"schema":1,"bulk_updated_at":"2026-12-22T10:01:56+00:00"},"cards":[
{"name":"Foot Headquarters","mana_cost":"","cmc":0.0,"type_line":"Land","oracle_text":"This land enters tapped.\nWhen this land enters, you gain 1 life.\n{T}: Add {W} or {B}.","colors":[],"color_identity":["B","W"],"keywords":[],"produced_mana":["B","W"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"063dd25b-d4b4-4e09-acae-8c52dcb40803"},
{"name":"Tranquil Cove","mana_cost":"","cmc":0.0,"type_line":"Land","oracle_text":"This land enters tapped.\nWhen this land enters, you gain 1 life.\n{T}: Add {W} or {U}.","colors":[],"color_identity":["U","W"],"keywords":[],"produced_mana":["U","W"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"5d641bf6-0f93-4189-8dc1-ec7ea446dade"},
{"name":"Bloodfell Caves","mana_cost":"","cmc":0.0,"type_line":"Land","oracle_text":"This land enters tapped.\nWhen this land enters, you gain 1 life.\n{T}: Add {B} or {R}.","colors":[],"color_identity":["B","R"],"keywords":[],"produced_mana":["B","R"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"64e29bfc-9313-4e8c-808c-bc27f6b018a6"},
{"name":"Vulcan","mana_cost":"","cmc":0.0,"type_line":"Land — Planet","oracle_text":"This land enters tapped.\nWhen this land enters, you gain 1 life.\n{T}: Add {W} or {U}.","colors":[],"color_identity":["U","W"],"keywords":[],"produced_mana":["U","W"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"c7b6bc1f-9161-415e-a097-d9c8cd81d4ae"},
{"name":"Brokers Hideout","mana_cost":"","cmc":0.0,"type_line":"Land","oracle_text":"When this land enters, sacrifice it. When you do, search your library for a basic Forest, Plains, or Island card, put it onto the battlefield tapped, then shuffle and you gain 1 life.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"bd002797-a545-4bee-88bf-b878436e7cca"},
{"name":"Radiant Fountain","mana_cost":"","cmc":0.0,"type_line":"Land","oracle_text":"When this land enters, you gain 2 life.\n{T}: Add {C}.","colors":[],"color_identity":[],"keywords":[],"produced_mana":["C"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"6db442e5-fbcc-4456-a4c5-bea1aee3fc8e"},
{"name":"Glimmerpost","mana_cost":"","cmc":0.0,"type_line":"Land — Locus","oracle_text":"When this land enters, you gain 1 life for each Locus on the battlefield.\n{T}: Add {C}.","colors":[],"color_identity":[],"keywords":[],"produced_mana":["C"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"92c9aad6-35ec-425d-be7d-393328992820"},
{"name":"Growing Ranks","mana_cost":"{2}{G/W}{G/W}","cmc":4.0,"type_line":"Enchantment","oracle_text":"At the beginning of your upkeep, populate. (Create a token that's a copy of a creature token you control.)","colors":["G","W"],"color_identity":["G","W"],"keywords":["Populate"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"bec6fb31-60a3-432f-ba36-aebf172f8b27"},
{"name":"Trostani, Selesnya's Voice","mana_cost":"{G}{G}{W}{W}","cmc":4.0,"type_line":"Legendary Creature — Dryad","oracle_text":"Whenever another creature you control enters, you gain life equal to that creature's toughness.\n{1}{G}{W}, {T}: Populate. (Create a token that's a copy of a creature token you control.)","power":"2","toughness":"5","colors":["G","W"],"color_identity":["G","W"],"keywords":["Populate"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"e94ef397-f5c5-4b8d-ae27-528352fa1d1e"},
{"name":"Blind Obedience","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Enchantment","oracle_text":"Extort (Whenever you cast a spell, you may pay {W/B}. If you do, each opponent loses 1 life and you gain that much life.)\nArtifacts and creatures your opponents control enter tapped.","colors":["W"],"color_identity":["W"],"keywords":["Extort"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"5d998c09-7d89-4265-ada4-6d80cbf56dae"},
{"name":"Syndic of Tithes","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Creature — Human Cleric","oracle_text":"Extort (Whenever you cast a spell, you may pay {W/B}. If you do, each opponent loses 1 life and you gain that much life.)","power":"2","toughness":"2","colors":["W"],"color_identity":["W"],"keywords":["Extort"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8f5c52d2-0583-4c94-a043-15b2118877fa"},
{"name":"Dragon Fodder","mana_cost":"{1}{R}","cmc":2.0,"type_line":"Sorcery","oracle_text":"Create two 1/1 red Goblin creature tokens.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d0d2c45b-b6e3-4999-bdab-976e8f0d6617"},
{"name":"Exsanguinate","mana_cost":"{X}{B}{B}","cmc":2.0,"type_line":"Sorcery","oracle_text":"Each opponent loses X life. You gain life equal to the life lost this way.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8164b1e8-3350-465e-8a17-75f57d326344"},
{"name":"Snakeskin Veil","mana_cost":"{G}","cmc":1.0,"type_line":"Instant","oracle_text":"Put a +1/+1 counter on target creature you control. It gains hexproof until end of turn. (It can't be the target of spells or abilities your opponents control.)","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"1e6a24be-8281-41c1-a5ba-b68f0ef1d7b8"},
{"name":"Gaea's Gift","mana_cost":"{1}{G}","cmc":2.0,"type_line":"Instant","oracle_text":"Put a +1/+1 counter on target creature you control. It gains reach, trample, hexproof, and indestructible until end of turn. (It can't be the target of spells or abilities your opponents control. Damage and effects that say \"destroy\" don't destroy it.)","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"2cb95721-56c8-4008-8055-579a5a97fc8b"},
{"name":"Assure // Assemble","mana_cost":"{G/W}{G/W} // {4}{G}{W}","cmc":8.0,"type_line":"Instant // Instant","colors":["G","W"],"color_identity":["G","W"],"keywords":[],"layout":"split","legalities":{"commander":"legal"},"card_faces":[{"name":"Assure","mana_cost":"{G/W}{G/W}","type_line":"Instant","oracle_text":"Put a +1/+1 counter on target creature. That creature gains indestructible until end of turn."},{"name":"Assemble","mana_cost":"{4}{G}{W}","type_line":"Instant","oracle_text":"Create three 2/2 green and white Elf Knight creature tokens with vigilance."}],"oracle_id":"087018b6-6355-4534-9a35-9336b4b7fccc"},
{"name":"Feat of Resistance","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Instant","oracle_text":"Put a +1/+1 counter on target creature you control. It gains protection from the color of your choice until end of turn. (It can't be blocked, targeted, dealt damage, enchanted, or equipped by anything of that color.)","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"2038f505-7b03-4c63-bc44-c5139729dd05"},
{"name":"Gilded Light","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Instant","oracle_text":"You gain shroud until end of turn. (You can't be the target of spells or abilities.)\nCycling {2} ({2}, Discard this card: Draw a card.)","colors":["W"],"color_identity":["W"],"keywords":["Cycling"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f7e7b2aa-9fd2-41dd-b11e-3a233530dc83"},
{"name":"Ivory Mask","mana_cost":"{2}{W}{W}","cmc":4.0,"type_line":"Enchantment","oracle_text":"You have shroud. (You can't be the target of spells or abilities.)","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"028bc726-0e86-4c53-9648-625153ae4b01"},
{"name":"Spectral Guardian","mana_cost":"{2}{W}{W}","cmc":4.0,"type_line":"Creature — Spirit","oracle_text":"As long as this creature is untapped, noncreature artifacts have shroud. (They can't be the targets of spells or abilities.)","power":"2","toughness":"3","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"87d734bc-4e4d-4013-91ed-c6bf1dde824e"},
{"name":"Circle of Protection: Shadow","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Enchantment","oracle_text":"{1}: The next time a creature of your choice with shadow would deal damage to you this turn, prevent that damage.","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"07c42f46-800e-4d2a-b844-c125ab93190d"},
{"name":"Story Circle","mana_cost":"{1}{W}{W}","cmc":3.0,"type_line":"Enchantment","oracle_text":"As this enchantment enters, choose a color.\n{W}: The next time a source of your choice of the chosen color would deal damage to you this turn, prevent that damage.","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"7071aee8-b5ca-4be5-9ba0-2df7e3af303b"},
{"name":"Sphere of Law","mana_cost":"{3}{W}","cmc":4.0,"type_line":"Enchantment","oracle_text":"If a red source would deal damage to you, prevent 2 of that damage.","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a8da7c57-c60f-42b1-b611-64a0a43295f2"},
{"name":"Rem Karolus, Stalwart Slayer","mana_cost":"{1}{R}{W}","cmc":3.0,"type_line":"Legendary Creature — Human Knight","oracle_text":"Flying, haste\nIf a spell would deal damage to you or another permanent you control, prevent that damage.\nIf a spell would deal damage to an opponent or a permanent an opponent controls, it deals that much damage plus 1 instead.","power":"2","toughness":"3","colors":["R","W"],"color_identity":["R","W"],"keywords":["Flying","Haste"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"21971c8b-ff9b-40f8-8c9a-93d26c2615b7"},
{"name":"Maze of Ith","mana_cost":"","cmc":0.0,"type_line":"Land","oracle_text":"{T}: Untap target attacking creature. Prevent all combat damage that would be dealt to and dealt by that creature this turn.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"38a12bd7-4394-44a8-91a0-6a4ff7fa4f71"},
{"name":"Ignoble Soldier","mana_cost":"{2}{W}","cmc":3.0,"type_line":"Creature — Human Soldier","oracle_text":"Whenever this creature becomes blocked, prevent all combat damage that would be dealt by it this turn.","power":"3","toughness":"1","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"52a61983-53e2-440f-af03-cebe57b102f2"},
{"name":"Mtenda Lion","mana_cost":"{G}","cmc":1.0,"type_line":"Creature — Cat","oracle_text":"Whenever this creature attacks, defending player may pay {U}. If that player does, prevent all combat damage that would be dealt by this creature this turn.","power":"2","toughness":"1","colors":["G"],"color_identity":["G","U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"af029853-cfb0-403b-af51-141ba02ae2e4"},
{"name":"Woolly Razorback","mana_cost":"{2}{W}{W}","cmc":4.0,"type_line":"Creature — Boar Beast","oracle_text":"This creature enters with three ice counters on it.\nAs long as this creature has an ice counter on it, prevent all combat damage it would deal and it has defender.\nWhenever this creature blocks, remove an ice counter from it.","power":"7","toughness":"7","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"c5d27469-96e1-44ec-a887-2fc26f9e10d3"},
{"name":"Zealot il-Vec","mana_cost":"{2}{W}","cmc":3.0,"type_line":"Creature — Human Rebel","oracle_text":"Shadow (This creature can block or be blocked by only creatures with shadow.)\nWhenever this creature attacks and isn't blocked, you may have it deal 1 damage to target creature. If you do, prevent all combat damage this creature would deal this turn.","power":"1","toughness":"1","colors":["W"],"color_identity":["W"],"keywords":["Shadow"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"4107d0e3-608b-4024-b433-40c5d8b63549"},
{"name":"Mercenaries","mana_cost":"{3}{W}","cmc":4.0,"type_line":"Creature — Human Mercenary","oracle_text":"{3}: The next time this creature would deal damage to you this turn, prevent that damage. Any player may activate this ability.","power":"3","toughness":"3","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"9d96671c-7a98-48ec-b479-bc451e18264d"},
{"name":"Arbor Armament","mana_cost":"{G}","cmc":1.0,"type_line":"Instant","oracle_text":"Put a +1/+1 counter on target creature. That creature gains reach until end of turn. (It can block creatures with flying.)","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"504f21e8-82ac-4433-b5e9-640989480f58"},
{"name":"Thalia, Heretic Cathar","mana_cost":"{2}{W}","cmc":3.0,"type_line":"Legendary Creature — Human Soldier","oracle_text":"First strike\nCreatures and nonbasic lands your opponents control enter tapped.","power":"3","toughness":"2","colors":["W"],"color_identity":["W"],"keywords":["First strike"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"13be47e4-9da2-4f9e-baf0-db96f7777ccb"},
{"name":"Orb of Dreams","mana_cost":"{3}","cmc":3.0,"type_line":"Artifact","oracle_text":"Permanents enter tapped.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"2c24b7c3-7c90-4109-a4aa-d9cae6febf34"},
{"name":"Crawlspace","mana_cost":"{3}","cmc":3.0,"type_line":"Artifact","oracle_text":"No more than two creatures can attack you each combat.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"2296370c-fe34-4df6-92a5-260f1634bede"},
{"name":"Meekstone","mana_cost":"{1}","cmc":1.0,"type_line":"Artifact","oracle_text":"Creatures with power 3 or greater don't untap during their controllers' untap steps.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"5ba73182-30a7-4bad-9cb6-c0feecc2db33"},
{"name":"Teferi, Time Raveler","mana_cost":"{1}{W}{U}","cmc":3.0,"type_line":"Legendary Planeswalker — Teferi","oracle_text":"Each opponent can cast spells only any time they could cast a sorcery.\n+1: Until your next turn, you may cast sorcery spells as though they had flash.\n−3: Return up to one target artifact, creature, or enchantment to its owner's hand. Draw a card.","loyalty":"4","colors":["U","W"],"color_identity":["U","W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"ae7604bb-4818-45a3-960c-cf3d83f15964"},
{"name":"Karn, the Great Creator","mana_cost":"{4}","cmc":4.0,"type_line":"Legendary Planeswalker — Karn","oracle_text":"Activated abilities of artifacts your opponents control can't be activated.\n+1: Until your next turn, up to one target noncreature artifact becomes an artifact creature with power and toughness each equal to its mana value.\n−2: You may reveal an artifact card you own from outside the game or choose a face-up artifact card you own in exile. Put that card into your hand.","loyalty":"5","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a20dd48d-d344-4db1-b0e9-a2b71c3cc9d1"},
{"name":"Linvala, Keeper of Silence","mana_cost":"{2}{W}{W}","cmc":4.0,"type_line":"Legendary Creature — Angel","oracle_text":"Flying\nActivated abilities of creatures your opponents control can't be activated.","power":"3","toughness":"4","colors":["W"],"color_identity":["W"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"88dadc31-dfac-41b3-bf2a-65fa89e3c16d"},
{"name":"Trouble in Pairs","mana_cost":"{2}{W}{W}","cmc":4.0,"type_line":"Enchantment","oracle_text":"If an opponent would begin an extra turn, that player skips that turn instead.\nWhenever an opponent attacks you with two or more creatures, draws their second card each turn, or casts their second spell each turn, you draw a card.","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f349f58b-8cc8-45e4-9565-2b46fdf976c9"},
{"name":"Gerrard's Hourglass Pendant","mana_cost":"{1}","cmc":1.0,"type_line":"Legendary Artifact","oracle_text":"Flash\nIf a player would begin an extra turn, that player skips that turn instead.\n{4}, {T}, Exile Gerrard's Hourglass Pendant: Return to the battlefield tapped all artifact, creature, enchantment, and land cards in your graveyard that were put there from the battlefield this turn.","colors":[],"color_identity":[],"keywords":["Flash"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"01591d42-4ef8-471d-beda-d31186bba6a6"},
{"name":"Mirri, Weatherlight Duelist","mana_cost":"{1}{G}{W}","cmc":3.0,"type_line":"Legendary Creature — Cat Warrior","oracle_text":"First strike\nWhenever Mirri attacks, each opponent can't block with more than one creature this combat.\nAs long as Mirri is tapped, no more than one creature can attack you each combat.","power":"3","toughness":"2","colors":["G","W"],"color_identity":["G","W"],"keywords":["First strike"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"60bc9cd2-2e03-4889-b1ef-fdab9a9a6d08"},
{"name":"Alabaster Leech","mana_cost":"{W}","cmc":1.0,"type_line":"Creature — Leech","oracle_text":"White spells you cast cost {W} more to cast.","power":"1","toughness":"3","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8a8b032e-90b7-4782-b854-b575f316d641"},
{"name":"Due Respect","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Instant","oracle_text":"Permanents enter tapped this turn.\nDraw a card.","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"1c367fa2-844a-4083-9484-c6def1dee8a8"},
{"name":"Time Warp","mana_cost":"{3}{U}{U}","cmc":5.0,"type_line":"Sorcery","oracle_text":"Target player takes an extra turn after this one.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"dbd6a94b-62ff-4a10-9d52-bdd90b26e425"},
{"name":"The Eternal Wanderer","mana_cost":"{4}{W}{W}","cmc":6.0,"type_line":"Legendary Planeswalker","oracle_text":"No more than one creature can attack The Eternal Wanderer each combat.\n+1: Exile up to one target artifact or creature. Return that card to the battlefield under its owner's control at the beginning of that player's next end step.\n0: Create a 2/2 white Samurai creature token with double strike.\n−4: For each player, choose a creature that player controls. Each player sacrifices all creatures they control not chosen this way.","loyalty":"5","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"20a1671d-e8a4-4cf1-87a7-f2f6319f4b9e"},
{"name":"Dark Confidant","mana_cost":"{1}{B}","cmc":2.0,"type_line":"Creature — Human Wizard","oracle_text":"At the beginning of your upkeep, reveal the top card of your library and put that card into your hand. You lose life equal to its mana value.","power":"2","toughness":"1","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"2068185c-1b50-47d0-aa3f-bf505d199428"},
{"name":"Words of Wisdom","mana_cost":"{1}{U}","cmc":2.0,"type_line":"Instant","oracle_text":"You draw two cards, then each other player draws a card.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"cff1b9bb-2a4c-4522-94a4-a674f942e376"},
{"name":"Balance of Power","mana_cost":"{3}{U}{U}","cmc":5.0,"type_line":"Sorcery","oracle_text":"If target opponent has more cards in hand than you, draw cards equal to the difference.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"c57ee68e-6832-4d4c-b710-fc03a2c10a9c"},
{"name":"Kobayashi Maru Scenario","mana_cost":"{1}{U}{U}","cmc":3.0,"type_line":"Enchantment","oracle_text":"At the beginning of your upkeep, choose one that hasn't been chosen —\n• Hail — Return up to one target creature an opponent controls with mana value 3 or less to its owner's hand.\n• Sensors — Draw two cards.\n• Transport — Create two 1/1 red Officer creature tokens.\n• Abandon Ship — You lose the game.","colors":["U"],"color_identity":["U"],"keywords":["Sensors","Abandon Ship","Hail","Transport"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"2b7ac3e8-0a7d-4b8a-a6a6-4cacc9b4f9de"},
{"name":"Fable of the Mirror-Breaker // Reflection of Kiki-Jiki","cmc":3.0,"type_line":"Enchantment — Saga // Enchantment Creature — Goblin Shaman","color_identity":["R"],"keywords":["Transform","Treasure"],"layout":"transform","legalities":{"commander":"legal"},"card_faces":[{"name":"Fable of the Mirror-Breaker","mana_cost":"{2}{R}","type_line":"Enchantment — Saga","oracle_text":"(As this Saga enters and after your draw step, add a lore counter.)\nI — Create a 2/2 red Goblin Shaman creature token with \"Whenever this token attacks, create a Treasure token.\"\nII — You may discard up to two cards. If you do, draw that many cards.\nIII — Exile this Saga, then return it to the battlefield transformed under your control.","colors":["R"]},{"name":"Reflection of Kiki-Jiki","mana_cost":"","type_line":"Enchantment Creature — Goblin Shaman","oracle_text":"{1}, {T}: Create a token that's a copy of another target nonlegendary creature you control, except it has haste. Sacrifice it at the beginning of the next end step.","power":"2","toughness":"2","colors":["R"]}],"oracle_id":"c0957e5e-c71b-439c-931c-9f55d2f76ace"},
{"name":"Attunement","mana_cost":"{2}{U}","cmc":3.0,"type_line":"Enchantment","oracle_text":"Return this enchantment to its owner's hand: Draw three cards, then discard four cards.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"5ea46ccf-5e36-4889-bf64-00d4f327e9b2"},
{"name":"Tibalt's Trickery","mana_cost":"{1}{R}","cmc":2.0,"type_line":"Instant","oracle_text":"Counter target spell. Choose 1, 2, or 3 at random. Its controller mills that many cards, then exiles cards from the top of their library until they exile a nonland card with a different name than that spell. They may cast that card without paying its mana cost. Then they put the exiled cards on the bottom of their library in a random order.","colors":["R"],"color_identity":["R"],"keywords":["Mill"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"6623cb85-fb1e-4561-8b21-0977c25096c2"},
{"name":"Spara's Adjudicators","mana_cost":"{2}{G}{W}{U}","cmc":5.0,"type_line":"Creature — Cat Citizen","oracle_text":"When this creature enters, target creature an opponent controls can't attack or block until your next turn.\n{2}, Exile this card from your hand: Target land gains \"{T}: Add {G}, {W}, or {U}\" until this card is cast from exile. You may cast this card for as long as it remains exiled.","power":"4","toughness":"4","colors":["G","U","W"],"color_identity":["G","U","W"],"keywords":[],"produced_mana":["G","U","W"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"02718076-4c71-4bf5-988f-e6f94fbf0aef"},
{"name":"Emrakul, the Exigent Doom","mana_cost":"{10}","cmc":10.0,"type_line":"Legendary Creature — Eldrazi","oracle_text":"When you cast this spell, untap all lands you control.\nFlying, trample\nWard—Sacrifice three permanents.\n{3}, Exile this card from your hand: Target land gains \"{T}: Add {C}{C}\" until this card is cast from exile. You may cast this card for as long as it remains exiled.","power":"12","toughness":"12","colors":[],"color_identity":[],"keywords":["Flying","Trample","Ward"],"produced_mana":["C"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"4421ab7d-6d9b-4edd-b5a0-53a8ed84da6f"},
{"name":"Spelljack","mana_cost":"{3}{U}{U}{U}","cmc":6.0,"type_line":"Instant","oracle_text":"Counter target spell. If that spell is countered this way, exile it instead of putting it into its owner's graveyard. You may play it without paying its mana cost for as long as it remains exiled. (If it has X in its mana cost, X is 0.)","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"7687b2a7-816d-4416-979b-675e35e235fc"},
{"name":"Airbending Lesson","mana_cost":"{2}{W}","cmc":3.0,"type_line":"Instant — Lesson","oracle_text":"Airbend target nonland permanent. (Exile it. While it's exiled, its owner may cast it for {2} rather than its mana cost.)\nDraw a card.","colors":["W"],"color_identity":["W"],"keywords":["Airbend"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"e101b744-9175-4aa5-bf80-d6944359e538"},
{"name":"Self-Destruct","mana_cost":"{1}{R}","cmc":2.0,"type_line":"Instant","oracle_text":"Target creature you control deals X damage to any other target and X damage to itself, where X is its power.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"98bf6311-bc9b-4bf8-ac83-c041973b86d0"},
{"name":"Din of the Fireherd","mana_cost":"{5}{B/R}{B/R}{B/R}","cmc":8.0,"type_line":"Sorcery","oracle_text":"Create a 5/5 black and red Elemental creature token. Target opponent sacrifices a creature of their choice for each black creature you control, then sacrifices a land of their choice for each red creature you control.","colors":["B","R"],"color_identity":["B","R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"6480ab32-3a29-4449-8ff7-c8e43c320ed3"},
{"name":"Demon of Wailing Agonies","mana_cost":"{3}{B}{B}","cmc":5.0,"type_line":"Creature — Demon","oracle_text":"Flying\nLieutenant — As long as you control your commander, this creature gets +2/+2 and has \"Whenever this creature deals combat damage to a player, that player sacrifices a creature of their choice.\"","power":"4","toughness":"4","colors":["B"],"color_identity":["B"],"keywords":["Flying","Lieutenant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"2ee46c98-aee7-459a-80fa-4ed9d8a3acda"},
{"name":"Ulamog, the Defiler","mana_cost":"{10}","cmc":10.0,"type_line":"Legendary Creature — Eldrazi","oracle_text":"When you cast this spell, target opponent exiles the top half of their library, rounded up.\nWard—Sacrifice two permanents.\nUlamog enters with a number of +1/+1 counters on it equal to the greatest mana value among cards in exile.\nUlamog has annihilator X, where X is the number of +1/+1 counters on it.","power":"7","toughness":"7","colors":[],"color_identity":[],"keywords":["Ward"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"97836c48-8777-4b4e-98fb-e99204f38bdd"},
{"name":"Dance of the Dead","mana_cost":"{1}{B}","cmc":2.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature card in a graveyard\nWhen this Aura enters, if it's on the battlefield, it loses \"enchant creature card in a graveyard\" and gains \"enchant creature put onto the battlefield with this Aura.\" Put enchanted creature card onto the battlefield tapped under your control and attach this Aura to it. When this Aura leaves the battlefield, that creature's controller sacrifices it.\nEnchanted creature gets +1/+1 and doesn't untap during its controller's untap step.\nAt the beginning of the upkeep of enchanted creature's controller, that player may pay {1}{B}. If the player does, untap that creature.","colors":["B"],"color_identity":["B"],"keywords":["Enchant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"15d5b198-edbe-40f3-87e2-d72f7f0c58ab"},
{"name":"Doomsday Excruciator","mana_cost":"{B}{B}{B}{B}{B}{B}","cmc":6.0,"type_line":"Creature — Demon","oracle_text":"Flying\nWhen this creature enters, if it was cast, each player exiles all but the bottom six cards of their library face down.\nAt the beginning of your upkeep, draw a card.","power":"6","toughness":"6","colors":["B"],"color_identity":["B"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"ad0db433-a406-4ef0-8ffa-416af610c4e7"},
{"name":"Nightmare Shepherd","mana_cost":"{2}{B}{B}","cmc":4.0,"type_line":"Enchantment Creature — Demon","oracle_text":"Flying\nWhenever another nontoken creature you control dies, you may exile it. If you do, create a token that's a copy of that creature, except it's 1/1 and it's a Nightmare in addition to its other types.","power":"4","toughness":"4","colors":["B"],"color_identity":["B"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"b8ee0dfc-f588-43b6-ab96-f3a3c58a8a3d"},
{"name":"Giantbaiting","mana_cost":"{2}{R/G}","cmc":3.0,"type_line":"Sorcery","oracle_text":"Create a 4/4 red and green Giant Warrior creature token with haste. Exile it at the beginning of the next end step.\nConspire (As you cast this spell, you may tap two untapped creatures you control that share a color with it. When you do, copy it.)","colors":["G","R"],"color_identity":["G","R"],"keywords":["Conspire"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"894a220b-1372-4a76-b38f-bf0d7001af41"},
{"name":"Day of the Dragons","mana_cost":"{4}{U}{U}{U}","cmc":7.0,"type_line":"Enchantment","oracle_text":"When this enchantment enters, exile all creatures you control. Then create that many 5/5 red Dragon creature tokens with flying.\nWhen this enchantment leaves the battlefield, sacrifice all Dragons you control. Then return the exiled cards to the battlefield under your control.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"c4df259a-cdd4-420a-8e3d-7b69da5c9f6f"},
{"name":"Mizzix's Mastery","mana_cost":"{3}{R}","cmc":4.0,"type_line":"Sorcery","oracle_text":"Exile target card that's an instant or sorcery from your graveyard. For each card exiled this way, copy it, and you may cast the copy without paying its mana cost. Exile Mizzix's Mastery.\nOverload {5}{R}{R}{R} (You may cast this spell for its overload cost. If you do, change \"target\" in its text to \"each.\")","colors":["R"],"color_identity":["R"],"keywords":["Overload"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"40362fe0-a1a9-4d76-8c35-eac474b91af5"},
{"name":"Appa, Loyal Sky Bison","mana_cost":"{4}{W}{W}","cmc":6.0,"type_line":"Legendary Creature — Bison Ally","oracle_text":"Flying\nWhenever Appa enters or attacks, choose one —\n• Target creature you control gains flying until end of turn.\n• Airbend another target nonland permanent you control. (Exile it. While it's exiled, its owner may cast it for {2} rather than its mana cost.)","power":"4","toughness":"4","colors":["W"],"color_identity":["W"],"keywords":["Flying","Airbend"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"c6e28cf0-81c7-4f52-a29b-988cc6fd31ee"},
{"name":"Cyclonic Rift","mana_cost":"{1}{U}","cmc":2.0,"type_line":"Instant","oracle_text":"Return target nonland permanent you don't control to its owner's hand.\nOverload {6}{U} (You may cast this spell for its overload cost. If you do, change \"target\" in its text to \"each.\")","colors":["U"],"color_identity":["U"],"keywords":["Overload"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d75b9c82-1b49-4c3e-a1b5-aeef57d6644b"},
{"name":"The Eldest Reborn","mana_cost":"{4}{B}","cmc":5.0,"type_line":"Enchantment — Saga","oracle_text":"(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI — Each opponent sacrifices a creature or planeswalker of their choice.\nII — Each opponent discards a card.\nIII — Put target creature or planeswalker card from a graveyard onto the battlefield under your control.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"saga","legalities":{"commander":"legal"},"oracle_id":"44ed4c0c-a012-4895-a547-b04150553bba"},
{"name":"Afterlife from the Loam","mana_cost":"{5}{B}{B}{B}","cmc":8.0,"type_line":"Sorcery","oracle_text":"Delve (Each card you exile from your graveyard while casting this spell pays for {1}.)\nFor each player, choose up to one target creature card in that player's graveyard. Put those cards onto the battlefield under your control. They're Zombies in addition to their other types.","colors":["B"],"color_identity":["B"],"keywords":["Delve"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"151c867f-cc77-42de-9ae5-5fd2233ccdab"},
{"name":"Enduring Renewal","mana_cost":"{2}{W}{W}","cmc":4.0,"type_line":"Enchantment","oracle_text":"Play with your hand revealed.\nIf you would draw a card, reveal the top card of your library instead. If it's a creature card, put it into your graveyard. Otherwise, draw a card.\nWhenever a creature is put into your graveyard from the battlefield, return it to your hand.","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"47a080c4-ff04-4f52-aca0-2b8e4f4d931e"},
{"name":"Nim Deathmantle","mana_cost":"{2}","cmc":2.0,"type_line":"Artifact — Equipment","oracle_text":"Equipped creature gets +2/+2, has intimidate, and is a black Zombie. (A creature with intimidate can't be blocked except by artifact creatures and/or creatures that share a color with it.)\nWhenever a nontoken creature is put into your graveyard from the battlefield, you may pay {4}. If you do, return that card to the battlefield and attach this Equipment to it.\nEquip {4}","colors":[],"color_identity":[],"keywords":["Equip"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"66d41377-626d-4ae6-ba86-17bf0c8b3362"},
{"name":"Coram, the Undertaker","mana_cost":"{1}{B}{R}{G}","cmc":4.0,"type_line":"Legendary Creature — Human Warrior","oracle_text":"Coram gets +X/+0, where X is the greatest power among creature cards in all graveyards.\nWhenever Coram attacks, each player mills a card.\nDuring each of your turns, you may play a land and cast a spell from among cards in graveyards that were put there from libraries this turn.","power":"0","toughness":"5","colors":["B","G","R"],"color_identity":["B","G","R"],"keywords":["Mill"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"51c511c0-783a-456d-a7e2-959f6e8ddfc8"},
{"name":"Bilbo, Thief in the Night","mana_cost":"{1}{U}","cmc":2.0,"type_line":"Legendary Creature — Halfling Rogue","oracle_text":"Spells you cast from anywhere other than your hand cost {1} less to cast.\nWhenever Bilbo attacks, you may cast an artifact, instant, or sorcery spell from your graveyard. If an instant or sorcery spell cast this way would be put into your graveyard, exile it instead.","power":"2","toughness":"2","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"72a9a85d-7cfc-4b3c-82db-9d35be6c0982"},
{"name":"Arcane Bombardment","mana_cost":"{4}{R}{R}","cmc":6.0,"type_line":"Enchantment","oracle_text":"Whenever you cast your first instant or sorcery spell each turn, exile an instant or sorcery card at random from your graveyard. Then copy each card exiled with this enchantment. You may cast any number of the copies without paying their mana costs.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"1e36a42f-58e2-49bc-8c14-7f75e1d8ef98"},
{"name":"Serpent of the Pass","mana_cost":"{5}{U}{U}","cmc":7.0,"type_line":"Creature — Serpent","oracle_text":"If there are three or more Lesson cards in your graveyard, you may cast this spell as though it had flash.\nThis spell costs {1} less to cast for each noncreature, nonland card in your graveyard.","power":"6","toughness":"5","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"98e36c6e-a868-4679-a5b5-6f02097f560b"},
{"name":"Gravecrawler","mana_cost":"{B}","cmc":1.0,"type_line":"Creature — Zombie","oracle_text":"This creature can't block.\nYou may cast this card from your graveyard as long as you control a Zombie.","power":"2","toughness":"1","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"09ff28b1-b6c9-48e6-b12e-2f0e644f709f"},
{"name":"Oblivion Sower","mana_cost":"{6}","cmc":6.0,"type_line":"Creature — Eldrazi","oracle_text":"When you cast this spell, target opponent exiles the top four cards of their library, then you may put any number of land cards that player owns from exile onto the battlefield under your control.","power":"5","toughness":"8","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d39b9f64-dc9b-413f-8d05-e21ef46d6756"},
{"name":"Windborne Charge","mana_cost":"{2}{W}{W}","cmc":4.0,"type_line":"Sorcery","oracle_text":"Two target creatures you control each get +2/+2 and gain flying until end of turn.","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"b3ef64ad-a57e-44d9-9797-3f479741c497"},
{"name":"Binding the Old Gods","mana_cost":"{2}{B}{G}","cmc":4.0,"type_line":"Enchantment — Saga","oracle_text":"(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI — Destroy target nonland permanent an opponent controls.\nII — Search your library for a Forest card, put it onto the battlefield tapped, then shuffle.\nIII — Creatures you control gain deathtouch until end of turn.","colors":["B","G"],"color_identity":["B","G"],"keywords":[],"layout":"saga","legalities":{"commander":"legal"},"oracle_id":"4050e5b3-07c2-461c-9852-a2c081c0198d"},
{"name":"Termination Facilitator","mana_cost":"{1}{B}","cmc":2.0,"type_line":"Creature — Human Assassin","oracle_text":"{T}: Put a bounty counter on target creature or planeswalker. Activate only as a sorcery.\nWhenever a creature or planeswalker an opponent controls with a bounty counter on it is dealt damage, destroy it.","power":"1","toughness":"3","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"56edd306-8676-49c4-b3c3-5ff840536c3a"},
{"name":"Kardur's Vicious Return","mana_cost":"{2}{B}{R}","cmc":4.0,"type_line":"Enchantment — Saga","oracle_text":"(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI — You may sacrifice a creature. When you do, this Saga deals 3 damage to any target.\nII — Each player discards a card.\nIII — Return target creature card from your graveyard to the battlefield. Put a +1/+1 counter on it. It gains haste until your next turn.","colors":["B","R"],"color_identity":["B","R"],"keywords":[],"layout":"saga","legalities":{"commander":"legal"},"oracle_id":"6ca1d5ca-cc97-4783-9c0a-f47097f35ba8"},
{"name":"Liliana the Repentant","mana_cost":"{1}{B}","cmc":2.0,"type_line":"Legendary Creature — Human Warlock","oracle_text":"Whenever another creature or planeswalker you control enters, mill two cards.\nExhaust — {5}{B}: Return target creature or planeswalker card from your graveyard to the battlefield. Put a +1/+1 counter on Liliana. Activate only as a sorcery. (Activate each exhaust ability only once.)","power":"2","toughness":"2","colors":["B"],"color_identity":["B"],"keywords":["Exhaust","Mill"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"5eb4403f-f199-4f75-a7c6-e76783f9b07d"},
{"name":"Snuff Out","mana_cost":"{3}{B}","cmc":4.0,"type_line":"Instant","oracle_text":"If you control a Swamp, you may pay 4 life rather than pay this spell's mana cost.\nDestroy target nonblack creature. It can't be regenerated.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"324824cb-f938-401c-b9b5-d8908b431ef0"},
{"name":"Goldspan Dragon","mana_cost":"{3}{R}{R}","cmc":5.0,"type_line":"Creature — Dragon","oracle_text":"Flying, haste\nWhenever this creature attacks or becomes the target of a spell, create a Treasure token.\nTreasures you control have \"{T}, Sacrifice this artifact: Add two mana of any one color.\"","power":"4","toughness":"4","colors":["R"],"color_identity":["R"],"keywords":["Flying","Treasure","Haste"],"produced_mana":["B","G","R","U","W"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"716b3ea2-45b7-4a8f-af72-de7f4e510eff"},
{"name":"Champion of Lambholt","mana_cost":"{1}{G}{G}","cmc":3.0,"type_line":"Creature — Human Warrior","oracle_text":"Creatures with power less than this creature's power can't block creatures you control.\nWhenever another creature you control enters, put a +1/+1 counter on this creature.","power":"1","toughness":"1","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"c549b0fd-1e08-4873-952e-a14dc45a0fd2"},
{"name":"Dryad of the Ilysian Grove","mana_cost":"{2}{G}","cmc":3.0,"type_line":"Enchantment Creature — Nymph Dryad","oracle_text":"You may play an additional land on each of your turns.\nLands you control are every basic land type in addition to their other types.","power":"2","toughness":"4","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"bdbde5d0-f5e4-44da-b27c-b4ad6f374cc9"},
{"name":"Tempt with Discovery","mana_cost":"{3}{G}","cmc":4.0,"type_line":"Sorcery","oracle_text":"Tempting offer — Search your library for a land card and put it onto the battlefield. Each opponent may search their library for a land card and put it onto the battlefield. For each opponent who searches a library this way, search your library for a land card and put it onto the battlefield. Then each player who searched a library this way shuffles.","colors":["G"],"color_identity":["G"],"keywords":["Tempting offer"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"4baa6145-216e-476b-b178-aaaa1e633701"},
{"name":"Keeper of the Accord","mana_cost":"{3}{W}","cmc":4.0,"type_line":"Creature — Human Soldier","oracle_text":"At the beginning of each opponent's end step, if that player controls more creatures than you, create a 1/1 white Soldier creature token.\nAt the beginning of each opponent's end step, if that player controls more lands than you, you may search your library for a basic Plains card, put it onto the battlefield tapped, then shuffle.","power":"3","toughness":"4","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"49b9a3ac-d245-431a-bf40-64d1b8dc2b91"},
{"name":"Kediss, Emberclaw Familiar","mana_cost":"{1}{R}","cmc":2.0,"type_line":"Legendary Creature — Elemental Lizard","oracle_text":"Whenever a commander you control deals combat damage to an opponent, it deals that much damage to each other opponent.\nPartner (You can have two commanders if both have partner.)","power":"1","toughness":"1","colors":["R"],"color_identity":["R"],"keywords":["Partner"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d9c87cc2-943e-49b6-becc-748857549617"},
{"name":"Charging Cinderhorn","mana_cost":"{3}{R}","cmc":4.0,"type_line":"Creature — Elemental Ox","oracle_text":"Haste\nAt the beginning of each player's end step, if no creatures attacked this turn, put a fury counter on this creature. Then this creature deals damage equal to the number of fury counters on it to that player.","power":"4","toughness":"2","colors":["R"],"color_identity":["R"],"keywords":["Haste"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"397e0d30-a3bf-4b33-98b6-b880f8de5cbb"},
{"name":"Triumph of the Hordes","mana_cost":"{2}{G}{G}","cmc":4.0,"type_line":"Sorcery","oracle_text":"Until end of turn, creatures you control get +1/+1 and gain trample and infect. (Creatures with infect deal damage to creatures in the form of -1/-1 counters and to players in the form of poison counters.)","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"3ded0c0c-40ce-4d14-a9a6-b023bc19ee0e"},
{"name":"Taborax, Hope's Demise","mana_cost":"{2}{B}","cmc":3.0,"type_line":"Legendary Creature — Demon Cleric","oracle_text":"Flying\nTaborax has lifelink as long as it has five or more +1/+1 counters on it.\nWhenever another nontoken creature you control dies, put a +1/+1 counter on Taborax. If that creature was a Cleric, you may draw a card. If you do, you lose 1 life.","power":"2","toughness":"2","colors":["B"],"color_identity":["B"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"955abada-aba2-41c2-96ff-58e3679ad7e5"},
{"name":"Patron of the Valiant","mana_cost":"{3}{W}{W}","cmc":5.0,"type_line":"Creature — Angel","oracle_text":"Flying\nWhen this creature enters, put a +1/+1 counter on each creature you control with a +1/+1 counter on it.","power":"4","toughness":"4","colors":["W"],"color_identity":["W"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"4d36ea21-e8cb-442d-ba3f-c399289ac208"},
{"name":"Master Chef","mana_cost":"{2}{G}","cmc":3.0,"type_line":"Legendary Enchantment — Background","oracle_text":"Commander creatures you own have \"This creature enters with an additional +1/+1 counter on it\" and \"Other creatures you control enter with an additional +1/+1 counter on them.\"","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"9eab87ff-82a0-4655-b6ea-00b27e882449"},
{"name":"Coiling Oracle","mana_cost":"{G}{U}","cmc":2.0,"type_line":"Creature — Snake Elf Druid","oracle_text":"When this creature enters, reveal the top card of your library. If it's a land card, put it onto the battlefield. Otherwise, put that card into your hand.","power":"1","toughness":"1","colors":["G","U"],"color_identity":["G","U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"69fd4ddf-9ed8-4c56-bef3-9944daf05e4f"},
{"name":"The Mindskinner","mana_cost":"{U}{U}{U}","cmc":3.0,"type_line":"Legendary Enchantment Creature — Nightmare","oracle_text":"The Mindskinner can't be blocked.\nIf a source you control would deal damage to an opponent, prevent that damage and each opponent mills that many cards.","power":"10","toughness":"1","colors":["U"],"color_identity":["U"],"keywords":["Mill"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"2e3ec514-fc9e-4964-a493-2a6cc9e63630"},
{"name":"Bribery","mana_cost":"{3}{U}{U}","cmc":5.0,"type_line":"Sorcery","oracle_text":"Search target opponent's library for a creature card and put that card onto the battlefield under your control. Then that player shuffles.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"6d194882-ca37-49bb-ac9f-a751c53850a8"},
{"name":"Archetype of Finality","mana_cost":"{4}{B}{B}","cmc":6.0,"type_line":"Enchantment Creature — Gorgon","oracle_text":"Creatures you control have deathtouch.\nCreatures your opponents control lose deathtouch and can't have or gain deathtouch.","power":"2","toughness":"3","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"eb4e9ce9-1917-46b1-b01c-645f5920ef9c"},
{"name":"K'rrik, Son of Yawgmoth","mana_cost":"{4}{B/P}{B/P}{B/P}","cmc":7.0,"type_line":"Legendary Creature — Phyrexian Horror Minion","oracle_text":"({B/P} can be paid with either {B} or 2 life.)\nLifelink\nFor each {B} in a cost, you may pay 2 life rather than pay that mana.\nWhenever you cast a black spell, put a +1/+1 counter on K'rrik.","power":"2","toughness":"2","colors":["B"],"color_identity":["B"],"keywords":["Lifelink"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"cbe3a4e7-5dbe-4f58-8ee6-a1762b65acfd"},
{"name":"Gravitic Punch","mana_cost":"{3}{R}","cmc":4.0,"type_line":"Sorcery","oracle_text":"Target creature you control deals damage equal to its power to target player.\nJump-start (You may cast this card from your graveyard by discarding a card in addition to paying its other costs. Then exile this card.)","colors":["R"],"color_identity":["R"],"keywords":["Jump","Jump-start"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"90ea4c57-e0ff-4697-912c-c6e2dc873529"},
{"name":"Spectral Grasp","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature can't attack you or planeswalkers you control.\nEnchanted creature can't block creatures you control.","colors":["W"],"color_identity":["W"],"keywords":["Enchant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"4d2377fb-ac3b-453b-b632-abe918d72529"},
{"name":"Cultivate","mana_cost":"{2}{G}","cmc":3.0,"type_line":"Sorcery","oracle_text":"Search your library for up to two basic land cards, reveal those cards, put one onto the battlefield tapped and the other into your hand, then shuffle.","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8b755881-a72d-4e21-a369-d2924eb4585a"},
{"name":"Cleansing Wildfire","mana_cost":"{1}{R}","cmc":2.0,"type_line":"Sorcery","oracle_text":"Destroy target land. Its controller may search their library for a basic land card, put it onto the battlefield tapped, then shuffle.\nDraw a card.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"993b92f4-4160-4171-9e67-90dc935030fe"},
{"name":"Rancor","mana_cost":"{G}","cmc":1.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +2/+0 and has trample.\nWhen this Aura is put into a graveyard from the battlefield, return it to its owner's hand.","colors":["G"],"color_identity":["G"],"keywords":["Enchant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"9d2d6479-531c-4ce1-b52b-00e36fa63b64"},
{"name":"Reassembling Skeleton","mana_cost":"{1}{B}","cmc":2.0,"type_line":"Creature — Skeleton Warrior","oracle_text":"{1}{B}: Return this card from your graveyard to the battlefield tapped.","power":"1","toughness":"1","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"9dbc3530-b278-4c8d-b2cc-a09dfac9d5e5"},
{"name":"Eternal Witness","mana_cost":"{1}{G}{G}","cmc":3.0,"type_line":"Creature — Human Shaman","oracle_text":"When this creature enters, you may return target card from your graveyard to your hand.","power":"2","toughness":"1","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"30b24e8e-3b0e-4d8e-90f3-f66eb7c1858c"},
{"name":"Peregrin Took","mana_cost":"{2}{G}","cmc":3.0,"type_line":"Legendary Creature — Halfling Citizen","oracle_text":"If one or more tokens would be created under your control, those tokens plus an additional Food token are created instead. (It's an artifact with \"{2}, {T}, Sacrifice this token: You gain 3 life.\")\nSacrifice three Foods: Draw a card.","power":"2","toughness":"3","colors":["G"],"color_identity":["G"],"keywords":["Food"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"188da0ad-8524-4fb2-915e-1876dc9df89f"},
{"name":"Carrion Feeder","mana_cost":"{B}","cmc":1.0,"type_line":"Creature — Zombie","oracle_text":"This creature can't block.\nSacrifice a creature: Put a +1/+1 counter on this creature.","power":"1","toughness":"1","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a1cc5e37-b09a-4b7f-afd5-77c1c35aa425"},
{"name":"Arcbound Ravager","mana_cost":"{2}","cmc":2.0,"type_line":"Artifact Creature — Beast","oracle_text":"Sacrifice an artifact: Put a +1/+1 counter on this creature.\nModular 1 (This creature enters with a +1/+1 counter on it. When it dies, you may put its +1/+1 counters on target artifact creature.)","power":"0","toughness":"0","colors":[],"color_identity":[],"keywords":["Modular"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"62e7e7b1-9887-4d15-b0e5-a8ddc711bd88"},
{"name":"Ahriman","mana_cost":"{2}{B}","cmc":3.0,"type_line":"Creature — Eye Horror","oracle_text":"Flying, deathtouch\n{3}, Sacrifice another creature or artifact: Draw a card.","power":"2","toughness":"2","colors":["B"],"color_identity":["B"],"keywords":["Deathtouch","Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"37d1d507-25dc-4cd0-b51e-2f1e9b24832c"},
{"name":"Batterskull","mana_cost":"{5}","cmc":5.0,"type_line":"Artifact — Equipment","oracle_text":"Living weapon (When this Equipment enters, create a 0/0 black Phyrexian Germ creature token, then attach this to it.)\nEquipped creature gets +4/+4 and has vigilance and lifelink.\n{3}: Return this Equipment to its owner's hand.\nEquip {5}","colors":[],"color_identity":[],"keywords":["Equip","Living weapon"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d12e5ce0-5705-4c35-9a93-b883db52c80c"},
{"name":"Nettlecyst","mana_cost":"{3}","cmc":3.0,"type_line":"Artifact — Equipment","oracle_text":"Living weapon (When this Equipment enters, create a 0/0 black Phyrexian Germ creature token, then attach this to it.)\nEquipped creature gets +1/+1 for each artifact and/or enchantment you control.\nEquip {2}","colors":[],"color_identity":[],"keywords":["Equip","Living weapon"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"04c7f4fe-2098-4311-866d-6733c08d5178"},
{"name":"Krumar Initiate","mana_cost":"{1}{B}","cmc":2.0,"type_line":"Creature — Human Cleric","oracle_text":"{X}{B}, {T}, Pay X life: This creature endures X. Activate only as a sorcery. (Put X +1/+1 counters on it or create an X/X white Spirit creature token.)","power":"2","toughness":"2","colors":["B"],"color_identity":["B"],"keywords":["Endure"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"65a7fb13-77b9-44ea-9e0e-34daef82eb69"},
{"name":"Fortress Kin-Guard","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Creature — Dog Soldier","oracle_text":"When this creature enters, it endures 1. (Put a +1/+1 counter on it or create a 1/1 white Spirit creature token.)","power":"1","toughness":"2","colors":["W"],"color_identity":["W"],"keywords":["Endure"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"fa3ed0f6-e44e-433d-80d3-824de5e6135a"},
{"name":"Warden of the Grove","mana_cost":"{2}{G}","cmc":3.0,"type_line":"Creature — Hydra","oracle_text":"At the beginning of your end step, put a +1/+1 counter on this creature.\nWhenever another nontoken creature you control enters, it endures X, where X is the number of counters on this creature. (Put X +1/+1 counters on the creature that entered or create an X/X white Spirit creature token.)","power":"2","toughness":"2","colors":["G"],"color_identity":["G"],"keywords":["Endure"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"13bf8103-3db3-4ee6-a6bb-441aabfd9e41"},
{"name":"Zuko, Firebending Master","mana_cost":"{1}{R}","cmc":2.0,"type_line":"Legendary Creature — Human Noble Ally","oracle_text":"First strike\nFirebending X, where X is the number of experience counters you have. (Whenever this creature attacks, add X {R}. This mana lasts until end of combat.)\nWhenever you cast a spell during combat, you get an experience counter.","power":"2","toughness":"2","colors":["R"],"color_identity":["R"],"keywords":["First strike","Firebending"],"produced_mana":["R"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"33db6dc8-2c88-4a7f-8d4d-3bc9fb6544b2"},
{"name":"Fire Nation Palace","mana_cost":"","cmc":0.0,"type_line":"Land","oracle_text":"This land enters tapped unless you control a basic land.\n{T}: Add {R}.\n{1}{R}, {T}: Target creature you control gains firebending 4 until end of turn. (Whenever it attacks, add {R}{R}{R}{R}. This mana lasts until end of combat.)","colors":[],"color_identity":["R"],"keywords":[],"produced_mana":["R"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f2000fb8-39c6-4ad6-a020-5245faaa1eba"},
{"name":"Boiling Rock Rioter","mana_cost":"{2}{B}","cmc":3.0,"type_line":"Creature — Human Rogue Ally","oracle_text":"Firebending 1 (Whenever this creature attacks, add {R}. This mana lasts until end of combat.)\nTap an untapped Ally you control: Exile target card from a graveyard.\nWhenever this creature attacks, you may cast an Ally spell from among cards you own exiled with this creature.","power":"3","toughness":"3","colors":["B"],"color_identity":["B"],"keywords":["Firebending"],"produced_mana":["R"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"5193172c-9024-409e-bd9e-0387971d65fe"},
{"name":"Chromatic Orrery","mana_cost":"{7}","cmc":7.0,"type_line":"Legendary Artifact","oracle_text":"You may spend mana as though it were mana of any color.\n{T}: Add {C}{C}{C}{C}{C}.\n{5}, {T}: Draw a card for each color among permanents you control.","colors":[],"color_identity":[],"keywords":[],"produced_mana":["C"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"95c3976c-33f3-490b-bfd3-7f1af2fe0416"},
{"name":"Mycosynth Lattice","mana_cost":"{6}","cmc":6.0,"type_line":"Artifact","oracle_text":"All permanents are artifacts in addition to their other types.\nAll cards that aren't on the battlefield, spells, and permanents are colorless.\nPlayers may spend mana as though it were mana of any color.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"ae1f2ab5-c6a5-4d49-a746-3cb4668bf805"},
{"name":"Hostage Taker","mana_cost":"{2}{U}{B}","cmc":4.0,"type_line":"Creature — Human Pirate","oracle_text":"When this creature enters, exile another target creature or artifact until this creature leaves the battlefield. You may cast that card for as long as it remains exiled, and mana of any type can be spent to cast that spell.","power":"2","toughness":"3","colors":["B","U"],"color_identity":["B","U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"c5c2d209-e3ef-4b0d-85f5-e7402dcf09eb"},
{"name":"Grave Pact","mana_cost":"{1}{B}{B}{B}","cmc":4.0,"type_line":"Enchantment","oracle_text":"Whenever a creature you control dies, each other player sacrifices a creature of their choice.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"6f4ac4a4-53ec-4bc9-8f5c-d4b801d867b2"},
{"name":"Fleshbag Marauder","mana_cost":"{2}{B}","cmc":3.0,"type_line":"Creature — Zombie Warrior","oracle_text":"When this creature enters, each player sacrifices a creature of their choice.","power":"3","toughness":"1","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"4b1bf05e-753e-4350-a913-894cf3cecc0c"},
{"name":"Barter in Blood","mana_cost":"{2}{B}{B}","cmc":4.0,"type_line":"Sorcery","oracle_text":"Each player sacrifices two creatures of their choice.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"9167998d-5cac-47d7-99f2-f38122f7b8e7"},
{"name":"Cataclysm","mana_cost":"{2}{W}{W}","cmc":4.0,"type_line":"Sorcery","oracle_text":"Each player chooses from among the permanents they control an artifact, a creature, an enchantment, and a land, then sacrifices the rest.","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"b0479ca4-e925-4aa7-a4fa-f7e01f899ac5"},
{"name":"Tragic Arrogance","mana_cost":"{3}{W}{W}","cmc":5.0,"type_line":"Sorcery","oracle_text":"For each player, you choose from among the permanents that player controls an artifact, a creature, an enchantment, and a planeswalker. Then each player sacrifices all other nonland permanents they control.","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8a29bd35-33ef-4317-9fe5-8aaff5d7d64d"},
{"name":"Wildfire","mana_cost":"{4}{R}{R}","cmc":6.0,"type_line":"Sorcery","oracle_text":"Each player sacrifices four lands of their choice. Wildfire deals 4 damage to each creature.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"0da68ca2-07fd-4359-95a9-fb2f815e6ed0"},
{"name":"Abzan Falconer","mana_cost":"{2}{W}","cmc":3.0,"type_line":"Creature — Human Soldier","oracle_text":"Outlast {W} ({W}, {T}: Put a +1/+1 counter on this creature. Outlast only as a sorcery.)\nEach creature you control with a +1/+1 counter on it has flying.","power":"2","toughness":"3","colors":["W"],"color_identity":["W"],"keywords":["Outlast"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8b972819-507a-40a9-ab1f-1a674ea56083"},
{"name":"Bramblewood Paragon","mana_cost":"{1}{G}","cmc":2.0,"type_line":"Creature — Elf Warrior","oracle_text":"Each other Warrior creature you control enters with an additional +1/+1 counter on it.\nEach creature you control with a +1/+1 counter on it has trample.","power":"2","toughness":"2","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"be455184-c57d-4504-8c34-3be42bc3f04b"},
{"name":"Abzan Battle Priest","mana_cost":"{3}{W}","cmc":4.0,"type_line":"Creature — Human Cleric","oracle_text":"Outlast {W} ({W}, {T}: Put a +1/+1 counter on this creature. Outlast only as a sorcery.)\nEach creature you control with a +1/+1 counter on it has lifelink.","power":"3","toughness":"2","colors":["W"],"color_identity":["W"],"keywords":["Outlast"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"1b44fe0a-4a99-4166-b0b3-102b36b54ffa"},
{"name":"Cathedral Acolyte","mana_cost":"{1}{G}","cmc":2.0,"type_line":"Creature — Human Cleric","oracle_text":"Each creature you control with a counter on it has ward {1}. (Whenever it becomes the target of a spell or ability an opponent controls, counter it unless that player pays {1}.)\n{T}: Put a +1/+1 counter on target creature that entered this turn.","power":"1","toughness":"2","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"85fa4ed3-14e3-4eb0-b31b-62e2088321d0"},
{"name":"Kindred Boon","mana_cost":"{2}{W}{W}","cmc":4.0,"type_line":"Enchantment","oracle_text":"As this enchantment enters, choose a creature type.\n{1}{W}: Put a divinity counter on target creature you control of the chosen type.\nEach creature you control with a divinity counter on it has indestructible.","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f04441b0-755c-4e7b-a9e4-4e03b8175ab6"},
{"name":"Junk Winder","mana_cost":"{5}{U}{U}","cmc":7.0,"type_line":"Creature — Serpent","oracle_text":"Affinity for tokens (This spell costs {1} less to cast for each token you control.)\nWhenever a token you control enters, tap target nonland permanent an opponent controls. It doesn't untap during its controller's next untap step.","power":"5","toughness":"6","colors":["U"],"color_identity":["U"],"keywords":["Affinity"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"5b677e88-bcc9-4a55-9c89-8bbd0e2344dc"},
{"name":"Icy Blast","mana_cost":"{X}{U}","cmc":1.0,"type_line":"Instant","oracle_text":"Tap X target creatures.\nFerocious — If you control a creature with power 4 or greater, those creatures don't untap during their controllers' next untap steps.","colors":["U"],"color_identity":["U"],"keywords":["Ferocious"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f49302c5-8510-4360-841c-a59f53f87e0b"},
{"name":"Frost Breath","mana_cost":"{2}{U}","cmc":3.0,"type_line":"Instant","oracle_text":"Tap up to two target creatures. Those creatures don't untap during their controller's next untap step.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"382097b3-f753-493c-bde4-101c0538feb4"},
{"name":"Sleep","mana_cost":"{2}{U}{U}","cmc":4.0,"type_line":"Sorcery","oracle_text":"Tap all creatures target player controls. Those creatures don't untap during that player's next untap step.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"9b93ff69-f195-4d72-8e1d-574c3e53bca8"},
{"name":"Procrastinate","mana_cost":"{X}{U}","cmc":1.0,"type_line":"Sorcery","oracle_text":"Tap target creature. Put twice X stun counters on it. (If a permanent with a stun counter would become untapped, remove one from it instead.)","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"6f8fa68e-e961-4ae1-b27d-22d87e90f26b"},
{"name":"Winter Orb","mana_cost":"{2}","cmc":2.0,"type_line":"Artifact","oracle_text":"As long as this artifact is untapped, players can't untap more than one land during their untap steps.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"1dcbd583-3388-4b34-a7cd-131648aa6abd"},
{"name":"Thrill of Possibility","mana_cost":"{1}{R}","cmc":2.0,"type_line":"Instant","oracle_text":"As an additional cost to cast this spell, discard a card.\nDraw two cards.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"1cb0610b-a731-42c2-b93f-0a29f63cebf4"},
{"name":"Big Score","mana_cost":"{3}{R}","cmc":4.0,"type_line":"Instant","oracle_text":"As an additional cost to cast this spell, discard a card.\nDraw two cards and create two Treasure tokens. (They're artifacts with \"{T}, Sacrifice this token: Add one mana of any color.\")","colors":["R"],"color_identity":["R"],"keywords":["Treasure"],"produced_mana":["B","G","R","U","W"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a5cbd257-c836-493e-bb1a-76242619dea2"},
{"name":"Cathartic Reunion","mana_cost":"{1}{R}","cmc":2.0,"type_line":"Sorcery","oracle_text":"As an additional cost to cast this spell, discard two cards.\nDraw three cards.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"0f3c3e5f-6af3-4af2-8703-4ccc8ed8f675"},
{"name":"Thirst for Knowledge","mana_cost":"{2}{U}","cmc":3.0,"type_line":"Instant","oracle_text":"Draw three cards. Then discard two cards unless you discard an artifact card.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"939e6f71-185e-41f2-9d54-72cce06f1dce"},
{"name":"Wheel of Fortune","mana_cost":"{2}{R}","cmc":3.0,"type_line":"Sorcery","oracle_text":"Each player discards their hand, then draws seven cards.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a8abd966-de7b-46a3-8ac7-8747ab35653a"},
{"name":"Case of the Crimson Pulse","mana_cost":"{2}{R}","cmc":3.0,"type_line":"Enchantment — Case","oracle_text":"When this Case enters, discard a card, then draw two cards.\nTo solve — You have no cards in hand. (If unsolved, solve at the beginning of your end step.)\nSolved — At the beginning of your upkeep, discard your hand, then draw two cards.","colors":["R"],"color_identity":["R"],"keywords":["Solved"],"layout":"case","legalities":{"commander":"legal"},"oracle_id":"955504bc-050a-42a2-b2e4-ab213183b2be"},
{"name":"Lightning Axe","mana_cost":"{R}","cmc":1.0,"type_line":"Instant","oracle_text":"As an additional cost to cast this spell, discard a card or pay {5}.\nLightning Axe deals 5 damage to target creature.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"81b90905-fbc0-426a-a084-c3300533abb4"},
{"name":"Magmatic Insight","mana_cost":"{R}","cmc":1.0,"type_line":"Sorcery","oracle_text":"As an additional cost to cast this spell, discard a land card.\nDraw two cards.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"6a9031b6-3f4d-4a36-90e1-ac77b8518cee"},
{"name":"Artificer's Epiphany","mana_cost":"{2}{U}","cmc":3.0,"type_line":"Instant","oracle_text":"Draw two cards. If you control no artifacts, discard a card.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"ed10bb4c-f7ef-4046-8dde-465041b55078"},
{"name":"Hypothesizzle","mana_cost":"{3}{U}{R}","cmc":5.0,"type_line":"Instant","oracle_text":"Draw two cards. Then you may discard a nonland card. When you do, Hypothesizzle deals 4 damage to target creature.","colors":["R","U"],"color_identity":["R","U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"e4e6cb61-f673-4f36-b95c-c84a68459503"},
{"name":"Tragic Lesson","mana_cost":"{2}{U}","cmc":3.0,"type_line":"Instant","oracle_text":"Draw two cards. Then discard a card unless you return a land you control to its owner's hand.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"516d1ac4-e831-44b6-8266-131dde7fe802"},
{"name":"Predict","mana_cost":"{1}{U}","cmc":2.0,"type_line":"Instant","oracle_text":"Choose a card name, then target player mills a card. If a card with the chosen name was milled this way, you draw two cards. Otherwise, you draw a card.","colors":["U"],"color_identity":["U"],"keywords":["Mill"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"72a7faa0-cb0c-4841-84f3-e340b19fe045"},
{"name":"Elixir of Immortality","mana_cost":"{1}","cmc":1.0,"type_line":"Artifact","oracle_text":"{2}, {T}: You gain 5 life. Shuffle this artifact and your graveyard into their owner's library.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"204b71fc-4d5f-40dd-903d-56c733171d84"},
{"name":"Kozilek, Butcher of Truth","mana_cost":"{10}","cmc":10.0,"type_line":"Legendary Creature — Eldrazi","oracle_text":"When you cast this spell, draw four cards.\nAnnihilator 4 (Whenever this creature attacks, defending player sacrifices four permanents of their choice.)\nWhen Kozilek is put into a graveyard from anywhere, its owner shuffles their graveyard into their library.","power":"12","toughness":"12","colors":[],"color_identity":[],"keywords":["Annihilator"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"7b8528b0-71eb-4c9e-bed9-aa2d2e84038f"},
{"name":"Echo of Eons","mana_cost":"{4}{U}{U}","cmc":6.0,"type_line":"Sorcery","oracle_text":"Each player shuffles their hand and graveyard into their library, then draws seven cards.\nFlashback {2}{U} (You may cast this card from your graveyard for its flashback cost. Then exile it.)","colors":["U"],"color_identity":["U"],"keywords":["Flashback"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"23d3e5fe-3f82-44cf-91a1-6646a12a0255"},
{"name":"Glittering Wish","mana_cost":"{G}{W}","cmc":2.0,"type_line":"Sorcery","oracle_text":"You may reveal a multicolored card you own from outside the game and put it into your hand. Exile Glittering Wish.","colors":["G","W"],"color_identity":["G","W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"45c29ac0-f9ca-4ab9-b93e-8b678509bcd7"},
{"name":"Lurrus of the Dream-Den","mana_cost":"{1}{W/B}{W/B}","cmc":3.0,"type_line":"Legendary Creature — Cat Nightmare","oracle_text":"Companion — Each permanent card in your starting deck has mana value 2 or less. (If this card is your chosen companion, you may put it into your hand from outside the game for {3} as a sorcery.)\nLifelink\nOnce during each of your turns, you may cast a permanent spell with mana value 2 or less from your graveyard.","power":"3","toughness":"2","colors":["B","W"],"color_identity":["B","W"],"keywords":["Lifelink","Companion"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"3bc757c1-3adb-4321-8832-8e1cc9e687f7"},
{"name":"Gigantosaurus","mana_cost":"{G}{G}{G}{G}{G}","cmc":5.0,"type_line":"Creature — Dinosaur","oracle_text":"","power":"10","toughness":"10","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"e666bae7-dd51-4921-8b89-7e8d423caba0"},
{"name":"Yargle, Glutton of Urborg","mana_cost":"{4}{B}","cmc":5.0,"type_line":"Legendary Creature — Frog Spirit","oracle_text":"","power":"9","toughness":"3","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"ed66cd31-958f-4b28-82a3-e04acc819afc"},
{"name":"Blightsteel Colossus","mana_cost":"{12}","cmc":12.0,"type_line":"Artifact Creature — Phyrexian Golem","oracle_text":"Trample, infect, indestructible\nIf Blightsteel Colossus would be put into a graveyard from anywhere, reveal Blightsteel Colossus and shuffle it into its owner's library instead.","power":"11","toughness":"11","colors":[],"color_identity":[],"keywords":["Indestructible","Trample","Infect"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"e80772e2-8623-4094-81a2-70828b2b151c"},
{"name":"Ivory Gargoyle","mana_cost":"{4}{W}","cmc":5.0,"type_line":"Creature — Gargoyle","oracle_text":"Flying\nWhen this creature dies, return it to the battlefield under its owner's control at the beginning of the next end step and you skip your next draw step.\n{4}{W}: Exile this creature.","colors":["W"],"color_identity":["W"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"e8cc9f83-4e4c-4820-9a7a-f82f728e9767"},
{"name":"Phytotitan","mana_cost":"{4}{G}{G}","cmc":6.0,"type_line":"Creature — Plant Elemental","oracle_text":"When this creature dies, return it to the battlefield tapped under its owner's control at the beginning of their next upkeep.","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"2541e0cd-2cc1-4e47-94e3-030c1cb1a6bd"},
{"name":"Molten Firebird","mana_cost":"{4}{R}","cmc":5.0,"type_line":"Creature — Phoenix","oracle_text":"Flying\nWhen this creature dies, return it to the battlefield under its owner's control at the beginning of the next end step and you skip your next draw step.\n{4}{R}: Exile this creature.","colors":["R"],"color_identity":["R"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"e91ed165-b86f-45e8-95b4-bce79da4ab5a"},
{"name":"Loyal Cathar // Unhallowed Cathar","cmc":2.0,"type_line":"Creature — Human Soldier // Creature — Zombie Soldier","color_identity":["B","W"],"keywords":["Vigilance","Transform"],"layout":"transform","legalities":{"commander":"legal"},"oracle_id":"bf28a2ed-cad7-48a7-9dec-06e43af73e9c","card_faces":[{"name":"Loyal Cathar","mana_cost":"{W}{W}","type_line":"Creature — Human Soldier","oracle_text":"Vigilance\nWhen this creature dies, return it to the battlefield transformed under your control at the beginning of the next end step.","colors":["W"]},{"name":"Unhallowed Cathar","mana_cost":"","type_line":"Creature — Zombie Soldier","oracle_text":"This creature can't block.","colors":["B"]}]},
{"name":"Zuko, Conflicted","mana_cost":"{B}{R}","cmc":2.0,"type_line":"Legendary Creature — Human Rogue","oracle_text":"At the beginning of your first main phase, choose one that hasn't been chosen and you lose 2 life —\n• Draw a card.\n• Put a +1/+1 counter on Zuko.\n• Add {R}.\n• Exile Zuko, then return him to the battlefield under an opponent's control.","colors":["B","R"],"color_identity":["B","R"],"keywords":[],"produced_mana":["R"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"b5fd82b9-77de-4358-9ce7-915cc809a889"},
{"name":"Matter Reshaper","mana_cost":"{2}{C}","cmc":3.0,"type_line":"Creature — Eldrazi","oracle_text":"({C} represents colorless mana.)\nWhen this creature dies, reveal the top card of your library. You may put that card onto the battlefield if it's a permanent card with mana value 3 or less. Otherwise, put that card into your hand.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"38538aff-b6f9-4c30-992e-7fd78da3c44a"},
{"name":"Brine Elemental","mana_cost":"{4}{U}{U}","cmc":6.0,"type_line":"Creature — Elemental","oracle_text":"Morph {5}{U}{U} (You may cast this card face down as a 2/2 creature for {3}. Turn it face up any time for its morph cost.)\nWhen this creature is turned face up, each opponent skips their next untap step.","colors":["U"],"color_identity":["U"],"keywords":["Morph"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"0e7b02fd-f2a3-493c-939b-ff9bca337774"},
{"name":"Laquatus's Creativity","mana_cost":"{4}{U}","cmc":5.0,"type_line":"Sorcery","oracle_text":"Target player draws cards equal to the number of cards in their hand, then discards that many cards.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d4a73cee-659b-4e1a-8821-a8d0a31c749f"},
{"name":"Containment Priest","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Creature — Human Cleric","oracle_text":"Flash\nIf a nontoken creature would enter and it wasn't cast, exile it instead.","colors":["W"],"color_identity":["W"],"keywords":["Flash"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8a76a9b9-3127-45fe-b20f-a8f643276281"},
{"name":"Nissa, Vastwood Seer // Nissa, Sage Animist","cmc":3.0,"type_line":"Legendary Creature — Elf Scout // Legendary Planeswalker — Nissa","color_identity":["G"],"keywords":["Transform"],"layout":"transform","legalities":{"commander":"legal"},"oracle_id":"35754a21-9fba-4370-a254-292918a777ba","card_faces":[{"name":"Nissa, Vastwood Seer","mana_cost":"{2}{G}","type_line":"Legendary Creature — Elf Scout","oracle_text":"When Nissa enters, you may search your library for a basic Forest card, reveal it, put it into your hand, then shuffle.\nWhenever a land you control enters, if you control seven or more lands, exile Nissa, then return her to the battlefield transformed under her owner's control.","colors":["G"]},{"name":"Nissa, Sage Animist","mana_cost":"","type_line":"Legendary Planeswalker — Nissa","oracle_text":"+1: Reveal the top card of your library. If it's a land card, put it onto the battlefield. Otherwise, put it into your hand.\n−2: Create Ashaya, the Awoken World, a legendary 4/4 green Elemental creature token.\n−7: Untap up to six target lands. They become 6/6 Elemental creatures. They're still lands.","colors":["G"]}]}
]}"###;

fn index() -> &'static Index {
    static INDEX: OnceLock<Index> = OnceLock::new();
    INDEX.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("roles-audit-oracle-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("oracle.json");
        std::fs::write(&path, ORACLE).unwrap();
        let index = Index::load(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        index
    })
}

/// (card, roles it must have, roles it must not have), the roles space separated.
fn check(cards: &[(&str, &str, &str)]) {
    let classifier = Classifier::new().unwrap();
    let mut wrong = Vec::new();
    for (name, has, not) in cards {
        let hits = index().lookup(name);
        assert_eq!(hits.len(), 1, "lookup {name}");
        let roles = classifier.classify(&index().cards[hits[0] as usize]).unwrap().roles;
        let is = |role: &str| roles.iter().any(|r| r == role);
        wrong.extend(has.split_whitespace().filter(|r| !is(r)).map(|r| format!("{name}: missing {r} in {roles:?}")));
        wrong.extend(not.split_whitespace().filter(|r| is(r)).map(|r| format!("{name}: unwanted {r} in {roles:?}")));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Class 1: a land's one life as it enters is not lifegain.
#[test]
fn land_one_life_is_incidental() {
    check(&[
        ("Foot Headquarters", "fixing", "lifegain"),
        ("Tranquil Cove", "fixing", "lifegain"),
        ("Bloodfell Caves", "fixing", "lifegain"),
        ("Vulcan", "fixing", "lifegain"),
        ("Brokers Hideout", "fixing", "lifegain"),
        ("Radiant Fountain", "lifegain", ""),
        ("Glimmerpost", "lifegain", ""),
    ]);
}

/// Class 2: populate is copy and tokens; extort is drain and lifegain.
#[test]
fn populate_copies_and_extort_drains() {
    check(&[
        ("Growing Ranks", "copy tokens", ""),
        ("Trostani, Selesnya's Voice", "copy tokens lifegain", ""),
        ("Blind Obedience", "drain lifegain stax", ""),
        ("Syndic of Tithes", "drain lifegain", ""),
        ("Dragon Fodder", "tokens", "copy"),
        ("Exsanguinate", "drain", ""),
    ]);
}

/// Class 3: a counter spell that shields, shroud or hexproof for you or a class, and circles.
#[test]
fn counter_and_shield_spells_protect() {
    check(&[
        ("Snakeskin Veil", "counters protection", ""),
        ("Gaea's Gift", "counters protection", ""),
        ("Assure // Assemble", "protection", ""),
        ("Feat of Resistance", "protection", ""),
        ("Gilded Light", "protection", ""),
        ("Ivory Mask", "protection", ""),
        ("Spectral Guardian", "protection", ""),
        ("Circle of Protection: Shadow", "protection", ""),
        ("Story Circle", "protection", ""),
        ("Sphere of Law", "protection", ""),
        ("Rem Karolus, Stalwart Slayer", "protection", ""),
        ("Maze of Ith", "protection", ""),
        ("Ignoble Soldier", "", "protection"),
        ("Mtenda Lion", "", "protection"),
        ("Woolly Razorback", "", "protection"),
        ("Zealot il-Vec", "removal", "protection"),
        ("Mercenaries", "", "protection"),
        ("Arbor Armament", "counters", "protection"),
    ]);
}

/// Class 4: enter tapped, attack caps, untap locks, timing and ability locks, skipped turns.
#[test]
fn standing_restrictions_are_stax() {
    check(&[
        ("Thalia, Heretic Cathar", "stax", ""),
        ("Orb of Dreams", "stax", ""),
        ("Crawlspace", "stax", ""),
        ("Meekstone", "stax", ""),
        ("Teferi, Time Raveler", "stax", ""),
        ("Karn, the Great Creator", "stax", ""),
        ("Linvala, Keeper of Silence", "stax", ""),
        ("Trouble in Pairs", "stax draw", "extra-phase"),
        ("Gerrard's Hourglass Pendant", "stax recursion reanimate", "extra-phase"),
        ("Mirri, Weatherlight Duelist", "stax", ""),
        ("Alabaster Leech", "", "stax"),
        ("Due Respect", "", "stax"),
        ("Time Warp", "extra-phase", "stax"),
        ("The Eternal Wanderer", "", "stax"),
    ]);
}

/// Class 5: the top card to hand, a bigger draw beside another's, modal draws; not compensation or loots.
#[test]
fn cards_netted_are_draw() {
    check(&[
        ("Dark Confidant", "draw", "selection"),
        ("Words of Wisdom", "draw", ""),
        ("Balance of Power", "draw", ""),
        ("Kobayashi Maru Scenario", "draw", ""),
        ("Fable of the Mirror-Breaker // Reflection of Kiki-Jiki", "selection", "draw"),
        ("Attunement", "selection", "draw"),
        ("Tibalt's Trickery", "counter", "draw"),
        ("Spara's Adjudicators", "", "draw"),
        ("Emrakul, the Exigent Doom", "", "draw"),
        ("Spelljack", "counter draw", ""),
    ]);
}

/// Class 6: airbend, a bite and an edict are removal; your own cards and libraries are not.
#[test]
fn opposing_permanents_only_are_removal() {
    check(&[
        ("Airbending Lesson", "removal", ""),
        ("Self-Destruct", "removal", ""),
        ("Din of the Fireherd", "removal", ""),
        ("Demon of Wailing Agonies", "removal", ""),
        ("Ulamog, the Defiler", "removal", ""),
        ("Dance of the Dead", "reanimate", "removal"),
        ("Doomsday Excruciator", "draw", "removal wipe"),
        ("Nightmare Shepherd", "copy tokens", "removal"),
        ("Giantbaiting", "tokens", "removal"),
        ("Day of the Dragons", "tokens", "wipe removal"),
        ("Mizzix's Mastery", "", "wipe removal"),
        ("Appa, Loyal Sky Bison", "", "removal"),
        ("Cyclonic Rift", "wipe removal", ""),
    ]);
}

/// Class 7: a creature or planeswalker card, mass and repeated returns, casting from the graveyard.
#[test]
fn graveyard_returns_and_casts() {
    check(&[
        ("The Eldest Reborn", "recursion reanimate", ""),
        ("Afterlife from the Loam", "reanimate", ""),
        ("Enduring Renewal", "recursion", ""),
        ("Nim Deathmantle", "reanimate", ""),
        ("Mizzix's Mastery", "recursion copy", ""),
        ("Coram, the Undertaker", "recursion", ""),
        ("Bilbo, Thief in the Night", "recursion", ""),
        ("Arcane Bombardment", "recursion", ""),
        ("Serpent of the Pass", "", "recursion"),
        ("Gravecrawler", "", "recursion"),
    ]);
}

/// Class 8: the other firm errors a general wording rule covers.
#[test]
fn remaining_firm_errors() {
    check(&[
        ("Oblivion Sower", "theft", "cheat"),
        ("Windborne Charge", "evasion", "anthem"),
        ("Binding the Old Gods", "removal ramp", "anthem"),
        ("Termination Facilitator", "removal", "counters"),
        ("Kardur's Vicious Return", "reanimate", "counters"),
        ("Liliana the Repentant", "reanimate recursion", "counters"),
        ("Snuff Out", "removal", "ramp"),
        ("Goldspan Dragon", "ramp tokens", "fixing"),
        ("Champion of Lambholt", "evasion counters", ""),
        ("Dryad of the Ilysian Grove", "ramp fixing", ""),
        ("Tempt with Discovery", "ramp fixing", ""),
        ("Keeper of the Accord", "ramp tokens", ""),
        ("Kediss, Emberclaw Familiar", "drain", ""),
        ("Charging Cinderhorn", "drain", ""),
        ("Triumph of the Hordes", "finisher anthem", ""),
        ("Taborax, Hope's Demise", "lifegain", ""),
        ("Patron of the Valiant", "counters", ""),
        ("Master Chef", "counters", ""),
        ("Coiling Oracle", "ramp", "selection"),
        ("The Mindskinner", "mill", "drain"),
        ("Bribery", "cheat theft", ""),
        ("Archetype of Finality", "anthem", ""),
        ("K'rrik, Son of Yawgmoth", "ramp", ""),
        ("Gravitic Punch", "", "drain"),
        ("Spectral Grasp", "", "evasion"),
        ("Cultivate", "ramp", ""),
        ("Cleansing Wildfire", "removal", "ramp"),
    ]);
}

/// Rulings 1 and 2: a card that returns only itself is neither recursion nor reanimate.
#[test]
fn ruling_1_and_2_returning_only_itself() {
    check(&[
        ("Rancor", "", "recursion reanimate"),
        ("Reassembling Skeleton", "", "recursion reanimate"),
        ("Nim Deathmantle", "reanimate", ""),
        ("Eternal Witness", "recursion", ""),
        ("Enduring Renewal", "recursion", ""),
    ]);
}

/// The same rulings on cards the rules tagged before the check read their own name and antecedent.
#[test]
fn ruling_1_and_2_self_returns_the_parent_tagged() {
    check(&[
        ("Ivory Gargoyle", "", "recursion reanimate"),
        ("Phytotitan", "", "recursion reanimate"),
        ("Molten Firebird", "", "recursion reanimate"),
        ("Loyal Cathar // Unhallowed Cathar", "", "recursion reanimate"),
    ]);
}

/// Near misses of the review's fixes: a blink of its own, a one-time top card, one skipped step, a loot aimed at a
/// player, and a replacement that holds creatures out rather than removing them.
#[test]
fn review_near_misses() {
    check(&[
        ("Zuko, Conflicted", "blink", ""),
        ("Nissa, Vastwood Seer // Nissa, Sage Animist", "draw", ""),
        ("Matter Reshaper", "", "draw"),
        ("Brine Elemental", "", "stax"),
        ("Laquatus's Creativity", "selection", "draw"),
        ("Containment Priest", "removal", ""),
    ]);
}

/// Ruling 3: sacrificing only Treasures, Foods, Clues or Blood is no outlet.
#[test]
fn ruling_3_artifact_token_outlets() {
    check(&[
        ("Peregrin Took", "", "sac-outlet"),
        ("Carrion Feeder", "sac-outlet", ""),
        ("Arcbound Ravager", "sac-outlet", ""),
        ("Ahriman", "sac-outlet", ""),
    ]);
}

/// Ruling 4: living weapon gives no tokens.
#[test]
fn ruling_4_living_weapon_makes_no_tokens() {
    check(&[("Batterskull", "", "tokens"), ("Nettlecyst", "", "tokens")]);
}

/// Ruling 5: endure is tokens, not counters.
#[test]
fn ruling_5_endure_is_tokens() {
    check(&[
        ("Krumar Initiate", "tokens", "counters"),
        ("Fortress Kin-Guard", "tokens", "counters"),
        ("Warden of the Grove", "tokens counters", ""),
    ]);
}

/// Ruling 6: firebending 2 or more, or X, is ramp; firebending 1 is not.
#[test]
fn ruling_6_firebending_two_or_more() {
    check(&[
        ("Zuko, Firebending Master", "ramp", ""),
        ("Fire Nation Palace", "ramp", ""),
        ("Boiling Rock Rioter", "", "ramp"),
    ]);
}

/// Ruling 7: all your mana as any colour is fixing; only for certain spells is not.
#[test]
fn ruling_7_spending_all_mana_as_any_colour() {
    check(&[("Chromatic Orrery", "fixing", ""), ("Mycosynth Lattice", "fixing", ""), ("Hostage Taker", "", "fixing")]);
}

/// Ruling 8: one permanent each is removal; two or more each, all or the rest is a wipe.
#[test]
fn ruling_8_edicts_and_mass_sacrifice() {
    check(&[
        ("Grave Pact", "removal", "wipe"),
        ("Fleshbag Marauder", "removal", "wipe"),
        ("Barter in Blood", "wipe", "removal"),
        ("Cataclysm", "wipe", "removal"),
        ("Tragic Arrogance", "wipe", "removal"),
        ("Wildfire", "wipe", "removal"),
        ("Din of the Fireherd", "removal", "wipe"),
    ]);
}

/// Ruling 9: a keyword for your creatures with counters is anthem; protection or lifelink is not.
#[test]
fn ruling_9_countered_creatures_only() {
    check(&[
        ("Abzan Falconer", "anthem evasion", ""),
        ("Bramblewood Paragon", "anthem", ""),
        ("Abzan Battle Priest", "lifegain", "anthem"),
        ("Cathedral Acolyte", "protection", "anthem"),
        ("Kindred Boon", "protection", "anthem"),
    ]);
}

/// Ruling 10: one missed untap step is not stax; standing locks and stun counters are.
#[test]
fn ruling_10_one_missed_untap_is_no_lock() {
    check(&[
        ("Junk Winder", "removal", "stax"),
        ("Icy Blast", "", "stax"),
        ("Frost Breath", "", "stax"),
        ("Sleep", "", "stax"),
        ("Meekstone", "stax", ""),
        ("Procrastinate", "stax", ""),
        ("Winter Orb", "stax", ""),
    ]);
}

/// Ruling 11: a spell that nets nothing is selection; wheels and permanents keep draw.
#[test]
fn ruling_11_spell_rummage_is_selection() {
    check(&[
        ("Thrill of Possibility", "selection", "draw"),
        ("Big Score", "selection", "draw"),
        ("Cathartic Reunion", "selection", "draw"),
        ("Thirst for Knowledge", "selection", "draw"),
        ("Wheel of Fortune", "draw wheel", ""),
        ("Case of the Crimson Pulse", "draw", ""),
        ("Lightning Axe", "removal", "selection"),
        ("Magmatic Insight", "selection", "draw"),
        ("Artificer's Epiphany", "draw", ""),
        ("Hypothesizzle", "draw", ""),
        ("Tragic Lesson", "draw", "selection"),
        ("Predict", "", "draw"),
    ]);
}

/// Ruling 12: your whole graveyard back is recursion, not as a safety trigger or in a wheel.
#[test]
fn ruling_12_shuffling_your_graveyard() {
    check(&[
        ("Elixir of Immortality", "recursion", ""),
        ("Kozilek, Butcher of Truth", "", "recursion"),
        ("Echo of Eons", "wheel", "recursion"),
    ]);
}

/// Ruling 13: a card from outside the game is not tutored.
#[test]
fn ruling_13_outside_the_game_is_no_tutor() {
    check(&[
        ("Karn, the Great Creator", "", "tutor"),
        ("Glittering Wish", "", "tutor"),
        ("Lurrus of the Dream-Den", "", "tutor"),
    ]);
}

/// Ruling 14: a huge creature is not a finisher for its size.
#[test]
fn ruling_14_size_is_no_finisher() {
    check(&[
        ("Gigantosaurus", "", "finisher"),
        ("Yargle, Glutton of Urborg", "", "finisher"),
        ("Blightsteel Colossus", "finisher", ""),
    ]);
}

/// JD's ruling: Steel Hellkite stays `wipe` and `removal`. The rules read neither (the sentence names combat damage), so
/// both come from its hand patch.
#[test]
fn steel_hellkite_keeps_wipe_and_removal() {
    let overrides: toml::Value =
        toml::from_str(include_str!("../../../../data/knowledge/roles_overrides.toml")).unwrap();
    let patch = overrides["patch"].as_array().unwrap().iter().find(|p| p["name"].as_str() == Some("Steel Hellkite"));
    let add: Vec<&str> = patch.unwrap()["add"].as_array().unwrap().iter().filter_map(toml::Value::as_str).collect();
    assert_eq!(add, ["wipe", "removal"]);
}
