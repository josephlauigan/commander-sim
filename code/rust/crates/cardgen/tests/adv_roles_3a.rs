//! Independent PR 3a review: real Oracle records, no production overrides or external catalog dependency.
use cardgen::knowledge::Index;
use cardgen::roles::{self, Assignment, RoleMap, RouteReason};
use std::sync::OnceLock;

// Verbatim records (classifier fields only) from the 2026-12-11 bulk catalog supplied with the brief.
const ORACLE: &str = r###"{"meta":{"schema":1,"bulk_updated_at":"2026-12-11T22:01:57.523+00:00"},"cards":[
{"name":"Procrastinate","mana_cost":"{X}{U}","cmc":1.0,"type_line":"Sorcery","oracle_text":"Tap target creature. Put twice X stun counters on it. (If a permanent with a stun counter would become untapped, remove one from it instead.)","color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"6f8fa68e-e961-4ae1-b27d-22d87e90f26b"},
{"name":"Trap the Trespassers","mana_cost":"{2}{U}","cmc":3.0,"type_line":"Instant","oracle_text":"Secret council — Each player secretly votes for a creature you don't control, then those votes are revealed. For each creature with one or more votes, put that many stun counters on it, then tap it. (If a permanent with a stun counter would become untapped, remove one from it instead.)","color_identity":["U"],"keywords":["Secret council"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"ef72af33-37fc-48ed-90d8-547c90e1609d"},
{"name":"Lodestone Needle // Guidestone Compass","cmc":2.0,"type_line":"Artifact // Artifact","color_identity":["U"],"keywords":["Craft","Transform","Explore","Flash"],"layout":"transform","legalities":{"commander":"legal"},"card_faces":[{"name":"Lodestone Needle","mana_cost":"{1}{U}","type_line":"Artifact","oracle_text":"Flash\nWhen this artifact enters, tap up to one target artifact or creature and put two stun counters on it.\nCraft with artifact {2}{U} ({2}{U}, Exile this artifact, Exile another artifact you control or an artifact card from your graveyard: Return this card transformed under its owner's control. Craft only as a sorcery.)","colors":["U"]},{"name":"Guidestone Compass","mana_cost":"","type_line":"Artifact","oracle_text":"{1}, {T}: Target creature you control explores. Activate only as a sorcery. (Reveal the top card of your library. Put that card into your hand if it's a land. Otherwise, put a +1/+1 counter on that creature, then put the card back or put it into your graveyard.)","colors":["U"]}],"oracle_id":"f429ca15-c578-4c1d-a604-fd5509c92dba"},
{"name":"Arena","mana_cost":"","cmc":0.0,"type_line":"Land","oracle_text":"{3}, {T}: Tap target creature you control and target creature of an opponent's choice they control. Those creatures fight each other. (Each deals damage equal to its power to the other.)","color_identity":[],"keywords":["Fight"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"12326d23-1fb5-4084-a23a-d6e2c90ea36c"},
{"name":"Blizzard Brawl","mana_cost":"{G}","cmc":1.0,"type_line":"Snow Sorcery","oracle_text":"Choose target creature you control and target creature you don't control. If you control three or more snow permanents, the creature you control gets +1/+0 and gains indestructible until end of turn. Then those creatures fight each other. (Each deals damage equal to its power to the other.)","color_identity":["G"],"keywords":["Fight"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"25a0fe3b-59c8-496a-a8d6-fca966ca6602"},
{"name":"Hog-Monkey Rampage","mana_cost":"{1}{R/G}","cmc":2.0,"type_line":"Instant","oracle_text":"Choose target creature you control and target creature an opponent controls. Put a +1/+1 counter on the creature you control if it has power 4 or greater. Then those creatures fight each other. (Each deals damage equal to its power to the other.)","color_identity":["G","R"],"keywords":["Fight"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"9e5df175-5f91-47f7-957c-63bac31f0858"},
{"name":"Golden Guardian // Gold-Forge Garrison","cmc":4.0,"type_line":"Artifact Creature — Golem // Land","color_identity":[],"keywords":["Transform","Fight","Defender"],"produced_mana":["B","G","R","U","W"],"layout":"transform","legalities":{"commander":"legal"},"card_faces":[{"name":"Golden Guardian","mana_cost":"{4}","type_line":"Artifact Creature — Golem","oracle_text":"Defender\n{2}: This creature fights another target creature you control. When this creature dies this turn, return it to the battlefield transformed under your control.","power":"4","toughness":"4","colors":[]},{"name":"Gold-Forge Garrison","mana_cost":"","type_line":"Land","oracle_text":"(Transforms from Golden Guardian.)\n{T}: Add two mana of any one color.\n{4}, {T}: Create a 4/4 colorless Golem artifact creature token.","colors":[]}],"oracle_id":"58afb897-4d57-4b53-a5c3-b532cb3d5180"},
{"name":"Neyith of the Dire Hunt","mana_cost":"{2}{G}{G}","cmc":4.0,"type_line":"Legendary Creature — Human Warrior","oracle_text":"Whenever one or more creatures you control fight or become blocked, draw a card.\nAt the beginning of combat on your turn, you may pay {2}{R/G}. If you do, double target creature's power until end of turn. That creature must be blocked this combat if able. ({R/G} can be paid with either {R} or {G}.)","power":"3","toughness":"3","color_identity":["G","R"],"keywords":["Double"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"aba04455-c13f-48f7-9674-56803b39a42b"},
{"name":"Grothama, All-Devouring","mana_cost":"{3}{G}{G}","cmc":5.0,"type_line":"Legendary Creature — Wurm","oracle_text":"Other creatures have \"Whenever this creature attacks, you may have it fight Grothama, All-Devouring.\"\nWhen Grothama leaves the battlefield, each player draws cards equal to the amount of damage dealt to Grothama this turn by sources they controlled.","power":"10","toughness":"8","color_identity":["G"],"keywords":["Fight"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"34fd52c1-3d81-4005-b826-eeefbd7fd874"},
{"name":"Affectionate Indrik","mana_cost":"{5}{G}","cmc":6.0,"type_line":"Creature — Beast","oracle_text":"When this creature enters, you may have it fight target creature you don't control. (Each deals damage equal to its power to the other.)","power":"4","toughness":"4","color_identity":["G"],"keywords":["Fight"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"88aa032d-dc11-4cae-81f3-ce66353963e0"},
{"name":"Foe-Razer Regent","mana_cost":"{5}{G}{G}","cmc":7.0,"type_line":"Creature — Dragon","oracle_text":"Flying\nWhen this creature enters, you may have it fight target creature you don't control.\nWhenever a creature you control fights, put two +1/+1 counters on it at the beginning of the next end step.","power":"4","toughness":"5","color_identity":["G"],"keywords":["Flying","Fight"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"e7dd3e2c-34a5-4097-b6d1-2ccd097fe57f"},
{"name":"Ancient Animus","mana_cost":"{1}{G}","cmc":2.0,"type_line":"Instant","oracle_text":"Put a +1/+1 counter on target creature you control if it's legendary. Then it fights target creature an opponent controls. (Each deals damage equal to its power to the other.)","color_identity":["G"],"keywords":["Fight"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"4c9a38f8-8fcb-45f9-8b70-e54298c7b485"},
{"name":"Smell Fear","mana_cost":"{1}{G}","cmc":2.0,"type_line":"Sorcery","oracle_text":"Proliferate. (Choose any number of permanents and/or players, then give each another counter of each kind already there.)\nTarget creature you control fights up to one target creature you don't control.","color_identity":["G"],"keywords":["Fight","Proliferate"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"c9739382-9fe0-4d24-b58e-1e45a88491b6"},
{"name":"Inscription of Abundance","mana_cost":"{1}{G}","cmc":2.0,"type_line":"Instant","oracle_text":"Kicker {2}{G}\nChoose one. If this spell was kicked, choose any number instead.\n• Put two +1/+1 counters on target creature.\n• Target player gains X life, where X is the greatest power among creatures they control.\n• Target creature you control fights target creature you don't control.","color_identity":["G"],"keywords":["Fight","Kicker"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a5e28749-18ea-4a2b-b7d9-905cf2913d4e"},
{"name":"Stunning Shot","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Sorcery","oracle_text":"Put two +1/+1 counters on up to one target creature you control. Tap up to one target creature an opponent controls and put a stun counter on it. (If a permanent with a stun counter would become untapped, remove one from it instead.)","color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"0c0bb9b0-e7e0-465e-826b-2e56032aed1b"},
{"name":"Solitary Sanctuary","mana_cost":"{2}{W}","cmc":3.0,"type_line":"Enchantment","oracle_text":"When this enchantment enters, tap target creature an opponent controls and put a stun counter on it. (If a permanent with a stun counter would become untapped, remove one from it instead.)\nWhenever you tap an untapped creature an opponent controls, put a +1/+1 counter on target creature you control.","color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"4c0a8eed-f2e2-4821-8011-6e6ad2081936"},
{"name":"Ultros, Obnoxious Octopus","mana_cost":"{1}{U}","cmc":2.0,"type_line":"Legendary Creature — Octopus","oracle_text":"Whenever you cast a noncreature spell, if at least four mana was spent to cast it, tap target creature an opponent controls and put a stun counter on it. (If a permanent with a stun counter would become untapped, remove one from it instead.)\nWhenever you cast a noncreature spell, if at least eight mana was spent to cast it, put eight +1/+1 counters on Ultros.","power":"2","toughness":"1","color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"b6f4b524-1081-4263-b7e4-9aee93131b31"},
{"name":"Lulu, Stern Guardian","mana_cost":"{2}{U}","cmc":3.0,"type_line":"Legendary Creature — Human Wizard","oracle_text":"Whenever an opponent attacks you, choose target creature attacking you. Put a stun counter on that creature.\n{3}{U}: Proliferate. (Choose any number of permanents and/or players, then give each another counter of each kind already there.)","power":"2","toughness":"3","color_identity":["U"],"keywords":["Proliferate"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"969fa9b9-161f-461e-8878-9ebcff5a2669"},
{"name":"Baloth Prime","mana_cost":"{3}{G}","cmc":4.0,"type_line":"Creature — Beast","oracle_text":"This creature enters tapped with six stun counters on it. (If a permanent with a stun counter would become untapped, remove one from it instead.)\nWhenever you sacrifice a land, create a tapped 4/4 green Beast creature token and untap this creature.\n{4}, Sacrifice a land: You gain 2 life.","power":"10","toughness":"10","color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"dba3dcc1-2177-4a8c-8cf3-7d4fb83c7a16"},
{"name":"Ambling Stormshell","mana_cost":"{3}{U}{U}","cmc":5.0,"type_line":"Creature — Turtle","oracle_text":"Ward {2}\nWhenever this creature attacks, put three stun counters on it and draw three cards. (If a permanent with a stun counter would become untapped, remove one from it instead.)\nWhenever you cast a Turtle spell, untap this creature.","power":"5","toughness":"9","color_identity":["U"],"keywords":["Ward"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"75070eaf-c931-46e5-9aa1-b849e33580c6"},
{"name":"Sleep-Cursed Faerie","mana_cost":"{U}","cmc":1.0,"type_line":"Creature — Faerie Wizard","oracle_text":"Flying, ward {2}\nThis creature enters tapped with three stun counters on it. (If it would become untapped, remove a stun counter from it instead.)\n{1}{U}: Untap this creature.","power":"3","toughness":"3","color_identity":["U"],"keywords":["Flying","Ward"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a17633aa-b1a7-4ae5-b051-6747975d8a2f"},
{"name":"Sanctuary Wall","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Artifact Creature — Wall","oracle_text":"Defender\n{2}{W}, {T}: Tap target creature. You may put a stun counter on it. If you do, put a stun counter on this creature. (If a permanent with a stun counter would become untapped, remove one from it instead.)","power":"0","toughness":"4","color_identity":["W"],"keywords":["Defender"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"83856c3a-652e-4afc-9dc0-0072324ac36f"},
{"name":"Skyclave Apparition","mana_cost":"{1}{W}{W}","cmc":3.0,"type_line":"Creature — Kor Spirit","oracle_text":"When this creature enters, exile up to one target nonland, nontoken permanent you don't control with mana value 4 or less.\nWhen this creature leaves the battlefield, the exiled card's owner creates an X/X blue Illusion creature token, where X is the mana value of the exiled card.","power":"2","toughness":"2","color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d90af00a-d322-4265-9954-7b1e80702e18"},
{"name":"Severance Priest","mana_cost":"{W}{B}{G}","cmc":3.0,"type_line":"Creature — Djinn Cleric","oracle_text":"Deathtouch\nWhen this creature enters, target opponent reveals their hand. You may choose a nonland card from it. If you do, exile that card.\nWhen this creature leaves the battlefield, the exiled card's owner creates an X/X white Spirit creature token, where X is the mana value of the exiled card.","power":"3","toughness":"3","color_identity":["B","G","W"],"keywords":["Deathtouch"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"3a38bf69-511f-4851-870f-8a65641d832e"},
{"name":"An Offer You Can't Refuse","mana_cost":"{U}","cmc":1.0,"type_line":"Instant","oracle_text":"Counter target noncreature spell. Its controller creates two Treasure tokens. (They're artifacts with \"{T}, Sacrifice this token: Add one mana of any color.\")","color_identity":["U"],"keywords":["Treasure"],"produced_mana":["B","G","R","U","W"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"234a734b-ba28-4f1b-9d01-3c3e7d516590"},
{"name":"Excavation Technique","mana_cost":"{3}{W}","cmc":4.0,"type_line":"Sorcery","oracle_text":"Demonstrate (When you cast this spell, you may copy it. If you do, choose an opponent to also copy it. Players may choose new targets for their copies.)\nDestroy target nonland permanent. Its controller creates two Treasure tokens.","color_identity":["W"],"keywords":["Treasure","Demonstrate"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"bcd3e6a1-7b76-408d-9236-3791c3e1064a"},
{"name":"Yes Man, Personal Securitron","mana_cost":"{2}{W}","cmc":3.0,"type_line":"Legendary Artifact Creature — Robot","oracle_text":"{T}: Target opponent gains control of Yes Man. When they do, you draw two cards and put a quest counter on Yes Man. Activate only during your turn.\nWild Card — When Yes Man leaves the battlefield, its owner creates a tapped 1/1 white Soldier creature token for each quest counter on it.","power":"2","toughness":"2","color_identity":["W"],"keywords":["Wild Card"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"16b8eab0-ccbd-4dbf-9998-82a4d85d0f77"},
{"name":"Pharika, God of Affliction","mana_cost":"{1}{B}{G}","cmc":3.0,"type_line":"Legendary Enchantment Creature — God","oracle_text":"Indestructible\nAs long as your devotion to black and green is less than seven, Pharika isn't a creature.\n{B}{G}: Exile target creature card from a graveyard. Its owner creates a 1/1 black and green Snake enchantment creature token with deathtouch.","power":"5","toughness":"5","color_identity":["B","G"],"keywords":["Indestructible"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"b7d05d00-1e69-4d11-bff0-c1ca2026aad6"},
{"name":"Prismari Command","mana_cost":"{1}{U}{R}","cmc":3.0,"type_line":"Instant","oracle_text":"Choose two —\n• Prismari Command deals 2 damage to any target.\n• Target player draws two cards, then discards two cards.\n• Target player creates a Treasure token.\n• Destroy target artifact.","color_identity":["R","U"],"keywords":["Treasure"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"fa3e28b1-131c-4223-81e0-18dfbab22c26"},
{"name":"Casey & Raph, Hotheads","mana_cost":"{4}{R}","cmc":5.0,"type_line":"Legendary Creature — Mutant Ninja Human Turtle","oracle_text":"When Casey & Raph enter, choose one or both. Each mode must target a different player.\n• Target player exiles the top card of their library. Until that player's next end step, they may play that card without paying its mana cost.\n• Target player creates two Treasure tokens.","power":"4","toughness":"4","color_identity":["R"],"keywords":["Treasure"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f20a5297-31ba-4bbd-810e-be23175a116f"},
{"name":"Marching Duodrone","mana_cost":"{2}","cmc":2.0,"type_line":"Artifact Creature — Construct","oracle_text":"Whenever this creature attacks, each player creates a Treasure token. (It's an artifact with \"{T}, Sacrifice this token: Add one mana of any color.\")","power":"2","toughness":"2","color_identity":[],"keywords":["Treasure"],"produced_mana":["B","G","R","U","W"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"939b77f1-d7c4-4e52-b487-5866145ace01"},
{"name":"Demonic Consultation","mana_cost":"{B}","cmc":1.0,"type_line":"Instant","oracle_text":"Choose a card name. Exile the top six cards of your library, then reveal cards from the top of your library until you reveal a card with the chosen name. Put that card into your hand and exile all other cards revealed this way.","color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"9a1412db-45ad-46ea-8f12-a85d203113d8"},
{"name":"Divining Witch","mana_cost":"{1}{B}","cmc":2.0,"type_line":"Creature — Human Spellshaper","oracle_text":"{1}{B}, {T}, Discard a card: Choose a card name. Exile the top six cards of your library, then reveal cards from the top of your library until you reveal a card with the chosen name. Put that card into your hand and exile all other cards revealed this way.","power":"1","toughness":"1","color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"ebd77c52-97ea-421f-99eb-c6e2263cdecf"},
{"name":"Spoils of the Vault","mana_cost":"{B}","cmc":1.0,"type_line":"Instant","oracle_text":"Choose a card name. Reveal cards from the top of your library until you reveal a card with that name, then put that card into your hand. Exile all other cards revealed this way, and you lose 1 life for each of the exiled cards.","color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"ef86f861-1fdf-4be0-9497-8adc064af3de"},
{"name":"Mirror-Mad Phantasm","mana_cost":"{3}{U}{U}","cmc":5.0,"type_line":"Creature — Spirit","oracle_text":"Flying\n{1}{U}: This creature's owner shuffles it into their library. If that player does, they reveal cards from the top of that library until a card named Mirror-Mad Phantasm is revealed. The player puts that card onto the battlefield and all other cards revealed this way into their graveyard.","power":"5","toughness":"1","color_identity":["U"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"fd26127d-6807-41e3-9dcf-20ef257d71d3"},
{"name":"Boon of Emrakul","mana_cost":"{2}{B}","cmc":3.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +3/-3.","color_identity":["B"],"keywords":["Enchant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"20d30d4d-cf38-41fe-a2ce-8327f7c87c01"},
{"name":"Immolation","mana_cost":"{R}","cmc":1.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +2/-2.","color_identity":["R"],"keywords":["Enchant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"9f40ad89-3767-4837-a078-f2dcfaf368df"},
{"name":"Weakness","mana_cost":"{B}","cmc":1.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets -2/-1.","color_identity":["B"],"keywords":["Enchant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f07a24c0-bf3c-4733-9473-c6be3b16950e"},
{"name":"Death's Approach","mana_cost":"{B}","cmc":1.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets -X/-X, where X is the number of creature cards in its controller's graveyard.","color_identity":["B"],"keywords":["Enchant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"7a1798d3-33fb-4092-a843-45a25f3b4e82"},
{"name":"Kagemaro's Clutch","mana_cost":"{3}{B}","cmc":4.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets -X/-X, where X is the number of cards in your hand.","color_identity":["B"],"keywords":["Enchant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f83f6ba0-bb23-4c62-8a16-b17f5fbc0740"},
{"name":"Flowstone Embrace","mana_cost":"{1}{R}","cmc":2.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature\n{T}: Enchanted creature gets +2/-2 until end of turn.","color_identity":["R"],"keywords":["Enchant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"18a45b81-1946-4be6-8f2c-8c21d11c86f8"},
{"name":"Flowstone Blade","mana_cost":"{R}","cmc":1.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature\n{R}: Enchanted creature gets +1/-1 until end of turn.","color_identity":["R"],"keywords":["Enchant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"77a77622-dc5b-4ff2-a98b-732d44c8856e"},
{"name":"Riot Spikes","mana_cost":"{B/R}","cmc":1.0,"type_line":"Enchantment — Aura","oracle_text":"({B/R} can be paid with either {B} or {R}.)\nEnchant creature\nEnchanted creature gets +2/-1.","color_identity":["B","R"],"keywords":["Enchant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"3df676fe-c4f8-41c0-9743-781090bdc547"},
{"name":"Twisted Experiment","mana_cost":"{1}{B}","cmc":2.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +3/-1.","color_identity":["B"],"keywords":["Enchant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"4066d4df-d98f-44cd-bf25-ebb5e9d9ddeb"},
{"name":"Skullclamp","mana_cost":"{1}","cmc":1.0,"type_line":"Artifact — Equipment","oracle_text":"Equipped creature gets +1/-1.\nWhenever equipped creature dies, draw two cards.\nEquip {1}","color_identity":[],"keywords":["Equip"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"65986c1b-8e51-4604-b685-d82fa7d1263a"},
{"name":"Craving of Yeenoghu","mana_cost":"{2}{R}","cmc":3.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature you control\nEnchanted creature gets +3/+2, has haste, and attacks each combat if able.\n{R}: Return this card from your graveyard to the battlefield attached to target creature you control. This Aura perpetually gains \"Enchanted creature gets -1/-1.\" Activate only as a sorcery.","color_identity":["R"],"keywords":["Enchant"],"layout":"normal","legalities":{"commander":"not_legal"},"oracle_id":"61373613-9017-49ec-9d41-d076aeeff2c0"},
{"name":"Aether Gust","mana_cost":"{1}{U}","cmc":2.0,"type_line":"Instant","oracle_text":"Choose target spell or permanent that's red or green. Its owner puts it on their choice of the top or bottom of their library.","color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"ecf1e378-d6bc-4ee0-800e-eb8a955d781f"},
{"name":"Subtlety","mana_cost":"{2}{U}{U}","cmc":4.0,"type_line":"Creature — Elemental Incarnation","oracle_text":"Flash\nFlying\nWhen this creature enters, choose up to one target creature spell or planeswalker spell. Its owner puts it on their choice of the top or bottom of their library.\nEvoke—Exile a blue card from your hand.","power":"3","toughness":"3","color_identity":["U"],"keywords":["Flying","Evoke","Flash"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"377179d5-ac83-4d34-b5b1-f3d8caa60f79"},
{"name":"Endless Detour","mana_cost":"{G}{W}{U}","cmc":3.0,"type_line":"Instant","oracle_text":"The owner of target spell, nonland permanent, or card in a graveyard puts it on their choice of the top or bottom of their library.","color_identity":["G","U","W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d65728cf-e9ce-46d8-a890-e1295b18cfbe"},
{"name":"Aetherspouts","mana_cost":"{3}{U}{U}","cmc":5.0,"type_line":"Instant","oracle_text":"For each attacking creature, its owner puts it on their choice of the top or bottom of their library.","color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"48369aec-a991-4bef-8554-01c84302b063"},
{"name":"Deglamer","mana_cost":"{1}{G}","cmc":2.0,"type_line":"Instant","oracle_text":"Choose target artifact or enchantment. Its owner shuffles it into their library.","color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"049d2e18-8fa9-44d9-8618-f675592cb624"},
{"name":"Unravel the Aether","mana_cost":"{1}{G}","cmc":2.0,"type_line":"Instant","oracle_text":"Choose target artifact or enchantment. Its owner shuffles it into their library.","color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"128e0bd1-ed1d-4f53-8dae-83ee95f6fa2a"},
{"name":"Floodpits Drowner","mana_cost":"{1}{U}","cmc":2.0,"type_line":"Creature — Merfolk","oracle_text":"Flash\nVigilance\nWhen this creature enters, tap target creature an opponent controls and put a stun counter on it.\n{1}{U}, {T}: Shuffle this creature and target creature with a stun counter on it into their owners' libraries.","power":"2","toughness":"1","color_identity":["U"],"keywords":["Vigilance","Flash"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"43c69d19-c06c-470a-bdba-a0335ff2d655"},
{"name":"Living Library","mana_cost":"{2}","cmc":2.0,"type_line":"Artifact Creature — Book Illusion","oracle_text":"{6}, Sacrifice this creature: Choose target creature or planeswalker an opponent controls. Its owner shuffles it into their library.","power":"0","toughness":"4","color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"81f022a7-fd19-4340-b8a0-6b11ab3e9d91"},
{"name":"Tolarian Contempt","mana_cost":"{3}{U}{U}","cmc":5.0,"type_line":"Enchantment","oracle_text":"When this enchantment enters, put a rejection counter on each creature your opponents control.\nAt the beginning of your end step, for each opponent, choose up to one target creature they control with a rejection counter on it. That creature's owner puts it on their choice of the top or bottom of their library.","color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"831623c9-8279-439e-a42b-ac47cacdb058"},
{"name":"Power of Persuasion","mana_cost":"{2}{U}","cmc":3.0,"type_line":"Sorcery","oracle_text":"Choose target creature an opponent controls, then roll a d20.\n1—9 | Return it to its owner's hand.\n10—19 | Its owner puts it on their choice of the top or bottom of their library.\n20 | Gain control of it until the end of your next turn.","color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"5c615c99-77b7-4bea-9286-1e8d257153fb"},
{"name":"Riftsweeper","mana_cost":"{1}{G}","cmc":2.0,"type_line":"Creature — Elf Shaman","oracle_text":"When this creature enters, choose target face-up exiled card. Its owner shuffles it into their library.","power":"2","toughness":"2","color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"1ba0dce5-e767-47cc-9967-174e52bce120"},
{"name":"Lembas","mana_cost":"{2}","cmc":2.0,"type_line":"Artifact — Food","oracle_text":"When this artifact enters, scry 1, then draw a card.\n{2}, {T}, Sacrifice this artifact: You gain 3 life.\nWhen this artifact is put into a graveyard from the battlefield, its owner shuffles it into their library.","color_identity":[],"keywords":["Scry"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f71fcdc3-5e96-416e-a49d-37019806e2e2"},
{"name":"Cerulean Sphinx","mana_cost":"{4}{U}{U}","cmc":6.0,"type_line":"Creature — Sphinx","oracle_text":"Flying\n{U}: This creature's owner shuffles it into their library.","power":"5","toughness":"5","color_identity":["U"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"296de325-cc1a-4cfa-a72d-80a2a5e18d10"},
{"name":"Blitz Hellion","mana_cost":"{3}{R}{G}","cmc":5.0,"type_line":"Creature — Hellion","oracle_text":"Trample, haste\nAt the beginning of the end step, this creature's owner shuffles it into their library.","power":"7","toughness":"7","color_identity":["G","R"],"keywords":["Haste","Trample"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"7ef3f240-05a5-4fc9-a977-a729010a53c2"},
{"name":"Weeping Angel","mana_cost":"{1}{U}{B}","cmc":3.0,"type_line":"Artifact Creature — Alien Angel","oracle_text":"Flash\nFirst strike, vigilance\nWhenever an opponent casts a creature spell, this creature isn't a creature until end of turn.\nIf this creature would deal combat damage to a creature, prevent that damage and that creature's owner shuffles it into their library.","power":"2","toughness":"2","color_identity":["B","U"],"keywords":["Vigilance","First strike","Flash"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"1a89c623-c9c3-443c-bbd3-834767b6bdb8"},
{"name":"Memory Lapse","mana_cost":"{1}{U}","cmc":2.0,"type_line":"Instant","oracle_text":"Counter target spell. If that spell is countered this way, put it on top of its owner's library instead of into that player's graveyard.","color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"bbfb3e4a-b389-4391-8141-13b68c0ef2e0"},
{"name":"Junktroller","mana_cost":"{4}","cmc":4.0,"type_line":"Artifact Creature — Golem","oracle_text":"Defender\n{T}: Put target card from a graveyard on the bottom of its owner's library.","power":"0","toughness":"6","color_identity":[],"keywords":["Defender"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"6ef46fd7-82db-45d3-b02e-7312384577f3"},
{"name":"Angel of the Dire Hour","mana_cost":"{5}{W}{W}","cmc":7.0,"type_line":"Creature — Angel","oracle_text":"Flash\nFlying\nWhen this creature enters, if you cast it from your hand, exile all attacking creatures.","power":"5","toughness":"4","color_identity":["W"],"keywords":["Flying","Flash"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8b1e6b7c-892d-4058-b183-9121cdd623f0"},
{"name":"Time Wipe","mana_cost":"{2}{W}{W}{U}","cmc":5.0,"type_line":"Sorcery","oracle_text":"Return a creature you control to its owner's hand, then destroy all creatures.","color_identity":["U","W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"36c78a5f-0148-4596-a346-f8e35037b694"},
{"name":"Life's Finale","mana_cost":"{4}{B}{B}","cmc":6.0,"type_line":"Sorcery","oracle_text":"Destroy all creatures, then search target opponent's library for up to three creature cards and put them into their graveyard. Then that player shuffles.","color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"0c1d5e6b-f6b6-4dc6-9bc1-3cc00b78da36"},
{"name":"Dread Cacodemon","mana_cost":"{7}{B}{B}{B}","cmc":10.0,"type_line":"Creature — Demon","oracle_text":"When this creature enters, if you cast it from your hand, destroy all creatures your opponents control, then tap all other creatures you control.","power":"8","toughness":"8","color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"1d34e78e-4fe9-44e1-88d3-a98fd64555a9"},
{"name":"Rancid Earth","mana_cost":"{1}{B}{B}","cmc":3.0,"type_line":"Sorcery","oracle_text":"Destroy target land.\nThreshold — If there are seven or more cards in your graveyard, instead destroy that land and Rancid Earth deals 1 damage to each creature and each player.","color_identity":["B"],"keywords":["Threshold"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"c1972a20-5308-4ee4-b234-751b805d30e4"},
{"name":"Perplexing Test","mana_cost":"{3}{U}{U}","cmc":5.0,"type_line":"Instant","oracle_text":"Choose one —\n• Return all creature tokens to their owners' hands.\n• Return all nontoken creatures to their owners' hands.","color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8682266c-2b0f-496e-b1c6-1fb338feac24"},
{"name":"Cresting Mosasaurus","mana_cost":"{6}{U}{U}","cmc":8.0,"type_line":"Creature — Dinosaur","oracle_text":"Emerge {6}{U} (You may cast this spell by sacrificing a creature and paying the emerge cost reduced by that creature's mana value.)\nWhen this creature enters, if you cast it, return each non-Dinosaur creature to its owner's hand.","power":"4","toughness":"8","color_identity":["U"],"keywords":["Emerge"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"bf245433-8e3b-47d7-b628-3cdae93c384d"},
{"name":"Denizen of the Deep","mana_cost":"{6}{U}{U}","cmc":8.0,"type_line":"Creature — Serpent","oracle_text":"When this creature enters, return each other creature you control to its owner's hand.","power":"11","toughness":"11","color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"fc1bb5b9-5e36-4154-b683-e62f4f66f2b6"},
{"name":"Scarab of the Unseen","mana_cost":"{2}","cmc":2.0,"type_line":"Artifact","oracle_text":"{T}, Sacrifice this artifact: Return all Auras attached to target permanent you own to their owners' hands. Draw a card at the beginning of the next turn's upkeep.","color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"5f085af7-ce66-4019-9516-d1650ee7b6e0"},
{"name":"Pull from Eternity","mana_cost":"{W}","cmc":1.0,"type_line":"Instant","oracle_text":"Put target face-up exiled card into its owner's graveyard.","color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"2903bd66-6948-445b-a18a-12e2ce1a86c3"},
{"name":"Zombie Apocalypse","mana_cost":"{3}{B}{B}{B}","cmc":6.0,"type_line":"Sorcery","oracle_text":"Return all Zombie creature cards from your graveyard to the battlefield tapped, then destroy all Humans.","color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8241277d-654f-4985-9d49-a22c1e59eec2"},
{"name":"Decree of Annihilation","mana_cost":"{8}{R}{R}","cmc":10.0,"type_line":"Sorcery","oracle_text":"Exile all artifacts, creatures, and lands from the battlefield, all cards from all graveyards, and all cards from all hands.\nCycling {5}{R}{R} ({5}{R}{R}, Discard this card: Draw a card.)\nWhen you cycle this card, destroy all lands.","color_identity":["R"],"keywords":["Cycling"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"6679b462-3c90-418c-8727-acd1a61d988b"}
]}"###;

fn fixture() -> &'static (Index, RoleMap) {
    static FIXTURE: OnceLock<(Index, RoleMap)> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("adv-roles-3a-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("oracle.json");
        std::fs::write(&path, ORACLE).unwrap();
        let index = Index::load(&path).unwrap();
        let map = roles::generate(&index, "").unwrap();
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
        (index, map)
    })
}

fn assigned(name: &str) -> &'static Assignment {
    let (index, map) = fixture();
    let hits = index.lookup(name);
    assert_eq!(hits.len(), 1, "fixture lookup: {name}");
    &map[&index.cards[hits[0] as usize].raw.oracle_id]
}

fn check(name: &str, required: &[&str], forbidden: &[&str]) {
    let a = assigned(name);
    for r in required {
        assert!(a.roles.iter().any(|have| have == r), "{name}: missing {r}; actual={a:?}");
    }
    for r in forbidden {
        assert!(!a.roles.iter().any(|have| have == r), "{name}: unexpected {r}; actual={a:?}");
    }
}

#[test]
fn procrastinate_stun_lock_accepts_twice_x_counters() {
    check("Procrastinate", &["stax"], &["counters"]);
}

#[test]
fn trap_the_trespassers_stun_lock_accepts_voted_opposing_creatures() {
    check("Trap the Trespassers", &["stax"], &["counters"]);
}

#[test]
#[ignore = "KNOWN GAP (not a 3a class): explore is not read as counters; the old counters role cited the stun line"]
fn lodestone_needle_convention_4_keeps_repeatable_explore_counters() {
    check("Lodestone Needle // Guidestone Compass", &["stax", "counters"], &[]);
}

#[test]
fn arena_convention_6_fight_each_other_removes_an_opposing_creature() {
    check("Arena", &["removal"], &[]);
}

#[test]
fn blizzard_brawl_convention_6_keeps_fight_removal_alongside_protection() {
    check("Blizzard Brawl", &["removal", "protection"], &[]);
}

#[test]
fn hog_monkey_rampage_fight_each_other_removes_an_opposing_creature() {
    check("Hog-Monkey Rampage", &["removal"], &[]);
}

#[test]
fn hog_monkey_rampage_fight_spell_counter_is_a_rider() {
    check("Hog-Monkey Rampage", &[], &["counters"]);
}

#[test]
fn real_stun_counters_are_stax_and_independent_counters_survive() {
    for name in ["Stunning Shot", "Solitary Sanctuary", "Ultros, Obnoxious Octopus", "Lulu, Stern Guardian"] {
        check(name, &["stax", "counters"], &[]);
    }
    check("Sanctuary Wall", &["stax"], &["counters"]);
    for name in ["Baloth Prime", "Ambling Stormshell", "Sleep-Cursed Faerie"] {
        check(name, &[], &["stax", "counters"]);
    }
}

#[test]
fn fight_conventions_4_and_6_distinguish_opponents_and_riders() {
    for name in ["Golden Guardian // Gold-Forge Garrison", "Neyith of the Dire Hunt", "Grothama, All-Devouring"] {
        check(name, &[], &["removal"]);
    }
    check("Affectionate Indrik", &["removal"], &[]);
    check("Foe-Razer Regent", &["removal", "counters"], &[]);
    check("Ancient Animus", &["removal"], &["counters"]);
    check("Smell Fear", &["removal", "counters"], &[]);
    check("Inscription of Abundance", &["removal", "counters"], &[]);
}

#[test]
fn c12_compensation_is_not_tokens_or_ramp_but_you_can_receive_target_player_tokens() {
    for name in ["Skyclave Apparition", "Severance Priest", "An Offer You Can't Refuse", "Excavation Technique"] {
        check(name, &[], &["tokens", "ramp"]);
    }
    for name in [
        "Yes Man, Personal Securitron",
        "Pharika, God of Affliction",
        "Prismari Command",
        "Casey & Raph, Hotheads",
        "Marching Duodrone",
    ] {
        check(name, &["tokens"], &[]);
    }
}

#[test]
fn name_tutors_find_the_named_card_without_draw_or_wipe() {
    for name in ["Demonic Consultation", "Divining Witch", "Spoils of the Vault"] {
        check(name, &["tutor"], &["draw", "wipe"]);
        assert_eq!(assigned(name).evidence["tutor"].rule, "name-tutor");
    }
    check("Mirror-Mad Phantasm", &[], &["tutor", "removal"]);
}

#[test]
fn aura_shrink_requires_hostile_persistent_toughness_reduction() {
    for name in ["Boon of Emrakul", "Immolation", "Weakness", "Death's Approach", "Kagemaro's Clutch"] {
        check(name, &["removal"], &[]);
        assert_eq!(assigned(name).evidence["removal"].rule, "aura-shrink");
    }
    for name in [
        "Flowstone Embrace",
        "Flowstone Blade",
        "Riot Spikes",
        "Twisted Experiment",
        "Skullclamp",
        "Craving of Yeenoghu",
    ] {
        check(name, &[], &["removal"]);
    }
}

#[test]
fn tuck_classifies_spells_permanents_and_attackers_independently() {
    for name in ["Aether Gust", "Endless Detour"] {
        check(name, &["counter", "removal"], &["wipe"]);
    }
    check("Subtlety", &["counter"], &["removal", "wipe"]);
    check("Aetherspouts", &["wipe"], &["counter", "removal"]);
    for name in [
        "Deglamer",
        "Unravel the Aether",
        "Floodpits Drowner",
        "Living Library",
        "Tolarian Contempt",
        "Power of Persuasion",
    ] {
        check(name, &["removal"], &["counter", "wipe"]);
    }
    for name in
        ["Riftsweeper", "Lembas", "Cerulean Sphinx", "Blitz Hellion", "Weeping Angel", "Memory Lapse", "Junktroller"]
    {
        check(name, &[], &["removal", "wipe"]);
    }
}

#[test]
fn c14_wipes_accept_riders_and_conditional_modes_but_not_own_or_zoned_cards() {
    for name in [
        "Angel of the Dire Hour",
        "Time Wipe",
        "Life's Finale",
        "Dread Cacodemon",
        "Rancid Earth",
        "Perplexing Test",
        "Cresting Mosasaurus",
        "Zombie Apocalypse",
        "Decree of Annihilation",
    ] {
        check(name, &["wipe"], &[]);
    }
    for name in ["Denizen of the Deep", "Scarab of the Unseen", "Pull from Eternity", "Spoils of the Vault"] {
        check(name, &[], &["wipe"]);
    }
}

#[test]
fn new_evidence_is_non_certain_and_routing_stays_consistent() {
    let (_, map) = fixture();
    let new = ["stun-lock", "name-tutor", "fight", "aura-shrink", "tuck", "tuck-spell", "tuck-all"];
    for (id, a) in map.iter() {
        assert_eq!(a.primary, a.roles.first().cloned().unwrap_or_default(), "{id}");
        assert_eq!(a.needs_llm, !a.route.is_empty(), "{id}");
        assert!(!a.route.contains(&RouteReason::RegexError), "{id}: {a:?}");
        for e in a.evidence.values().filter(|e| new.contains(&e.rule.as_str())) {
            assert!(!e.certain, "{id}: {e:?}");
        }
    }
    assert!(assigned("Affectionate Indrik").needs_llm);
    assert!(!assigned("Life's Finale").needs_llm);
}

#[test]
fn fixture_generation_is_byte_deterministic() {
    let (index, before) = fixture();
    let again = roles::generate(index, "").unwrap();
    assert_eq!(roles::bytes(before).unwrap(), roles::bytes(&again).unwrap());
}
