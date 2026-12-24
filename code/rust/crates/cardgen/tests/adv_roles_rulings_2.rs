//! Adversarial review of role rulings 15 to 20 (commit 9ef5977b5). Every row is a real card with its real Oracle text;
//! roles come from the rules alone (no hand patches).
//!
//! The `near_misses_*` and `long_lines_*` tests pass. The three `fails_*` tests are known gaps, ignored: they fail, and
//! the cards in them were already wrong at its parent 59c188f9f; each says why above it.

use cardgen::knowledge::{Card, Index};
use cardgen::roles::{Assignment, Classifier, RouteReason};
use std::sync::OnceLock;

const ORACLE: &str = r###"{"meta":{"schema":1,"bulk_updated_at":"2026-12-23T10:02:10+00:00"},"cards":[
{"name":"Stone of Erech","mana_cost":"{1}","cmc":1.0,"type_line":"Legendary Artifact","oracle_text":"If a creature an opponent controls would die, exile it instead.\n{2}, {T}, Sacrifice Stone of Erech: Exile target player's graveyard. Draw a card.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"73dad679-1edb-41c9-9d43-56dc93c3e9fe"},
{"name":"Ravenous Slime","mana_cost":"{2}{G}","cmc":3.0,"type_line":"Creature — Ooze","oracle_text":"This creature can't be blocked by creatures with power 2 or less.\nIf a creature an opponent controls would die, instead exile it and put a number of +1/+1 counters equal to that creature's power on this creature.","power":"1","toughness":"1","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"4696decb-7bff-4c6b-8a7b-9ec324faefde"},
{"name":"Head of the Hunt","mana_cost":"{2}{B}{B}","cmc":4.0,"type_line":"Creature — Wolf","oracle_text":"Flash\nIf a creature an opponent controls would die, exile it instead. When you do, create a 2/2 green Wolf creature token.","power":"4","toughness":"3","colors":["B"],"color_identity":["B"],"keywords":["Flash"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"0523e271-5e0b-4e4b-9eac-86f915d18952"},
{"name":"Vren, the Relentless","mana_cost":"{2}{U}{B}","cmc":4.0,"type_line":"Legendary Creature — Rat Rogue","oracle_text":"Ward {2}\nIf a creature an opponent controls would die, exile it instead.\nAt the beginning of each end step, create X 1/1 black Rat creature tokens with \"This token gets +1/+1 for each other Rat you control,\" where X is the number of creatures that were exiled under your opponents' control this turn.","power":"3","toughness":"4","colors":["B","U"],"color_identity":["B","U"],"keywords":["Ward"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"1216900e-93e3-41a4-b354-9c81938639c2"},
{"name":"The Darkness Crystal","mana_cost":"{2}{B}{B}","cmc":4.0,"type_line":"Legendary Artifact","oracle_text":"Black spells you cast cost {1} less to cast.\nIf a nontoken creature an opponent controls would die, instead exile it and you gain 2 life.\n{4}{B}{B}, {T}: Put target creature card exiled with The Darkness Crystal onto the battlefield tapped under your control with two additional +1/+1 counters on it.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"660f370a-b25b-4ea5-b765-7abf96899c1c"},
{"name":"Valentin, Dean of the Vein // Lisette, Dean of the Root","cmc":1.0,"type_line":"Legendary Creature — Vampire Warlock // Legendary Creature — Human Druid","card_faces":[{"name":"Valentin, Dean of the Vein","mana_cost":"{B}","type_line":"Legendary Creature — Vampire Warlock","oracle_text":"Menace, lifelink\nIf a nontoken creature an opponent controls would die, exile it instead. When you do, you may pay {2}. If you do, create a 1/1 black and green Pest creature token with \"When this token dies, you gain 1 life.\"","power":"1","toughness":"1","colors":["B"]},{"name":"Lisette, Dean of the Root","mana_cost":"{2}{G}{G}","type_line":"Legendary Creature — Human Druid","oracle_text":"Whenever you gain life, you may pay {1}. If you do, put a +1/+1 counter on each creature you control and those creatures gain trample until end of turn.","power":"4","toughness":"4","colors":["G"]}],"color_identity":["B","G"],"keywords":["Lifelink","Menace"],"layout":"modal_dfc","legalities":{"commander":"legal"},"oracle_id":"6e1aa07a-5d9b-4daf-8dc4-c1717360855f"},
{"name":"Dryad Militant","mana_cost":"{G/W}","cmc":1.0,"type_line":"Creature — Dryad Soldier","oracle_text":"({G/W} can be paid with either {G} or {W}.)\nIf an instant or sorcery card would be put into a graveyard from anywhere, exile it instead.","power":"2","toughness":"1","colors":["G","W"],"color_identity":["G","W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"b8ca5877-ac9e-4b15-8c23-c70f61b01895"},
{"name":"Emet-Selch, Unsundered // Hades, Sorcerer of Eld","cmc":3.0,"type_line":"Legendary Creature — Elder Wizard // Legendary Creature — Avatar","card_faces":[{"name":"Emet-Selch, Unsundered","mana_cost":"{1}{U}{B}","type_line":"Legendary Creature — Elder Wizard","oracle_text":"Vigilance\nWhenever Emet-Selch enters or attacks, draw a card, then discard a card.\nAt the beginning of your upkeep, if there are fourteen or more cards in your graveyard, you may transform Emet-Selch.","power":"2","toughness":"4","colors":["B","U"]},{"name":"Hades, Sorcerer of Eld","mana_cost":"","type_line":"Legendary Creature — Avatar","oracle_text":"Vigilance\nEcho of the Lost — During your turn, you may play cards from your graveyard.\nIf a card or token would be put into your graveyard from anywhere, exile it instead.","power":"6","toughness":"6","colors":["B","U"]}],"color_identity":["B","U"],"keywords":["Vigilance","Echo of the Lost","Transform"],"layout":"transform","legalities":{"commander":"legal"},"oracle_id":"3b102ccc-7629-457c-aba6-e9b00fd50c85"},
{"name":"Necrodominance","mana_cost":"{B}{B}{B}","cmc":3.0,"type_line":"Legendary Enchantment","oracle_text":"Skip your draw step.\nAt the beginning of your end step, you may pay any amount of life. If you do, draw that many cards.\nYour maximum hand size is five.\nIf a card or token would be put into your graveyard from anywhere, exile it instead.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a10b3e35-8cc4-450e-9e30-0fce8df0fea4"},
{"name":"Yawgmoth's Agenda","mana_cost":"{3}{B}{B}","cmc":5.0,"type_line":"Enchantment","oracle_text":"You can't cast more than one spell each turn.\nYou may play lands and cast spells from your graveyard.\nIf a card would be put into your graveyard from anywhere, exile it instead.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"72177c93-ed1f-47bd-99a6-ad229a292d46"},
{"name":"Baithook Angler // Hook-Haunt Drifter","cmc":2.0,"type_line":"Creature — Human Peasant // Creature — Spirit","card_faces":[{"name":"Baithook Angler","mana_cost":"{1}{U}","type_line":"Creature — Human Peasant","oracle_text":"Disturb {1}{U} (You may cast this card from your graveyard transformed for its disturb cost.)","power":"2","toughness":"1","colors":["U"]},{"name":"Hook-Haunt Drifter","mana_cost":"","type_line":"Creature — Spirit","oracle_text":"Flying\nIf Hook-Haunt Drifter would be put into a graveyard from anywhere, exile it instead.","power":"1","toughness":"2","colors":["U"]}],"color_identity":["U"],"keywords":["Flying","Transform","Disturb"],"layout":"transform","legalities":{"commander":"legal"},"oracle_id":"c6bb4b41-8dae-429a-b928-ae9d39c74711"},
{"name":"Gloomshrieker","mana_cost":"{1}{B}{G}","cmc":3.0,"type_line":"Enchantment Creature — Cat Beast","oracle_text":"Menace (This creature can't be blocked except by two or more creatures.)\nWhen this creature enters, return target permanent card from your graveyard to your hand.\nIf this creature would die, exile it instead.","power":"2","toughness":"1","colors":["B","G"],"color_identity":["B","G"],"keywords":["Menace"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"b58737a4-180e-4e2f-95ae-afd6d446d608"},
{"name":"Can't Stay Away","mana_cost":"{W}{B}","cmc":2.0,"type_line":"Sorcery","oracle_text":"Return target creature card with mana value 3 or less from your graveyard to the battlefield. It gains \"If this creature would die, exile it instead.\"\nFlashback {3}{W}{B} (You may cast this card from your graveyard for its flashback cost. Then exile it.)","colors":["B","W"],"color_identity":["B","W"],"keywords":["Flashback"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"69ae219e-bf97-4626-9b16-7901f51f0343"},
{"name":"Geth, Thane of Contracts","mana_cost":"{1}{B}{B}","cmc":3.0,"type_line":"Legendary Creature — Phyrexian Zombie","oracle_text":"Other creatures you control get -1/-1.\n{1}{B}{B}, {T}: Return target creature card from your graveyard to the battlefield. It gains \"If this creature would leave the battlefield, exile it instead of putting it anywhere else.\" Activate only as a sorcery.","power":"3","toughness":"4","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"b868de48-3271-4f33-94a4-3dd9b67dd72c"},
{"name":"Realmbreaker, the Invasion Tree","mana_cost":"{3}","cmc":3.0,"type_line":"Legendary Artifact","oracle_text":"{2}, {T}: Target opponent mills three cards. Put a land card from their graveyard onto the battlefield tapped under your control. It gains \"If this land would leave the battlefield, exile it instead of putting it anywhere else.\"\n{10}, {T}, Sacrifice Realmbreaker: Search your library for any number of Praetor cards, put them onto the battlefield, then shuffle.","colors":[],"color_identity":[],"keywords":["Mill"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"77398866-eebb-4091-b566-7726f8194a59"},
{"name":"Malicious Eclipse","mana_cost":"{1}{B}{B}","cmc":3.0,"type_line":"Sorcery","oracle_text":"All creatures get -2/-2 until end of turn. If a creature an opponent controls would die this turn, exile it instead.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"5beb8d6e-d3c1-46a5-8516-d6bf66413cff"},
{"name":"Cosmic Intervention","mana_cost":"{3}{W}","cmc":4.0,"type_line":"Instant","oracle_text":"If a permanent you control would be put into a graveyard from the battlefield this turn, exile it instead. Return it to the battlefield under its owner's control at the beginning of the next end step.\nForetell {1}{W} (During your turn, you may pay {2} and exile this card from your hand face down. Cast it on a later turn for its foretell cost.)","colors":["W"],"color_identity":["W"],"keywords":["Foretell"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"cddccc2a-a76e-48b3-b4dd-dfeab89e1619"},
{"name":"Dissipate","mana_cost":"{1}{U}{U}","cmc":3.0,"type_line":"Instant","oracle_text":"Counter target spell. If that spell is countered this way, exile it instead of putting it into its owner's graveyard.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"4b2e9aa9-6f91-41de-84b6-e9a89be06a53"},
{"name":"Kumano's Pupils","mana_cost":"{4}{R}","cmc":5.0,"type_line":"Creature — Human Shaman","oracle_text":"If a creature dealt damage by this creature this turn would die, exile it instead.","power":"3","toughness":"3","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f7f8a186-313e-4a29-bf4e-b6a200dfd1ed"},
{"name":"The War Doctor","mana_cost":"{2}{R}{W}","cmc":4.0,"type_line":"Legendary Creature — Time Lord Doctor","oracle_text":"Whenever one or more other permanents phase out and whenever one or more other cards are put into exile from anywhere, put a time counter on The War Doctor.\nWhenever The War Doctor attacks, it deals damage equal to the number of time counters on it to any target. If a creature dealt damage this way would die this turn, exile it instead.","power":"3","toughness":"5","colors":["R","W"],"color_identity":["R","W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d97553bf-6763-4a7b-8d82-1b438a22aa62"},
{"name":"Primeval Spawn","mana_cost":"{5}{W}{U}{B}{R}{G}","cmc":10.0,"type_line":"Creature — Avatar","oracle_text":"If this creature would enter and it wasn't cast or no mana was spent to cast it, exile it instead.\nVigilance, trample, lifelink\nWhen this creature leaves the battlefield, exile the top ten cards of your library. You may cast any number of spells with total mana value 10 or less from among them without paying their mana costs.","power":"10","toughness":"10","colors":["B","G","R","U","W"],"color_identity":["B","G","R","U","W"],"keywords":["Lifelink","Vigilance","Trample"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a11c6601-7e91-4def-bfea-bb34023ef3c6"},
{"name":"Rapid Augmenter","mana_cost":"{1}{U}{R}","cmc":3.0,"type_line":"Creature — Otter Artificer","oracle_text":"Haste\nWhenever another creature you control with base power 1 enters, it gains haste until end of turn.\nWhenever another creature you control enters, if it wasn't cast, put a +1/+1 counter on this creature and this creature can't be blocked this turn.","power":"1","toughness":"3","colors":["R","U"],"color_identity":["R","U"],"keywords":["Haste"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"098a43e3-341d-4b27-8c17-ef5990e21b0a"},
{"name":"Imoen, Wily Trickster","mana_cost":"{1}{U}{U}","cmc":3.0,"type_line":"Legendary Creature — Human Rogue Wizard","oracle_text":"Imoen can't be blocked.\nWhenever Imoen deals combat damage to a player, you may exile an instant or sorcery card from your graveyard. When you do, tap target creature an opponent controls. That creature doesn't untap during its controller's next untap step.","power":"3","toughness":"2","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"not_legal"},"oracle_id":"a5c74b7b-1a45-475d-b819-41c39b11af31"},
{"name":"Quiet Contemplation","mana_cost":"{2}{U}","cmc":3.0,"type_line":"Enchantment","oracle_text":"Whenever you cast a noncreature spell, you may pay {1}. If you do, tap target creature an opponent controls and it doesn't untap during its controller's next untap step.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f87dfde4-8c57-4543-826c-6b3cf9c11b90"},
{"name":"Guardian of Tazeem","mana_cost":"{3}{U}{U}","cmc":5.0,"type_line":"Creature — Sphinx","oracle_text":"Flying\nLandfall — Whenever a land you control enters, tap target creature an opponent controls. If that land is an Island, that creature doesn't untap during its controller's next untap step.","power":"4","toughness":"5","colors":["U"],"color_identity":["U"],"keywords":["Landfall","Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"06432957-decc-4ba2-95b1-cc9536a576d4"},
{"name":"Entangling Trap","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Enchantment","oracle_text":"Whenever you clash, tap target creature an opponent controls. If you won, that creature doesn't untap during its controller's next untap step. (This ability triggers after the clash ends.)","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"229b1e23-8e91-46e8-b0c3-1c5b2c9411da"},
{"name":"Winter's Night","mana_cost":"{R}{G}{W}","cmc":3.0,"type_line":"World Enchantment","oracle_text":"Whenever a player taps a snow land for mana, that player adds one mana of any type that land produced. That land doesn't untap during its controller's next untap step.","colors":["G","R","W"],"color_identity":["G","R","W"],"keywords":[],"produced_mana":["B","G","R","U","W"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"e4f73802-b639-47ab-a6c6-f761afa4e00e"},
{"name":"Tamiyo, Field Researcher","mana_cost":"{1}{G}{W}{U}","cmc":4.0,"type_line":"Legendary Planeswalker — Tamiyo","oracle_text":"+1: Choose up to two target creatures. Until your next turn, whenever either of those creatures deals combat damage, you draw a card.\n−2: Tap up to two target nonland permanents. They don't untap during their controller's next untap step.\n−7: Draw three cards. You get an emblem with \"You may cast spells from your hand without paying their mana costs.\"","loyalty":"4","colors":["G","U","W"],"color_identity":["G","U","W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"9cf99129-f51a-4418-a8cc-8ca2992b17fa"},
{"name":"Dovin, Architect of Law","mana_cost":"{4}{W}{U}","cmc":6.0,"type_line":"Legendary Planeswalker — Dovin","oracle_text":"+1: You gain 2 life and draw a card.\n−1: Tap target creature. It doesn't untap during its controller's next untap step.\n−9: Tap all permanents target opponent controls. That player skips their next untap step.","loyalty":"5","colors":["U","W"],"color_identity":["U","W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a3386efe-d6c5-4853-a4db-61460da3364a"},
{"name":"Shield of the Righteous","mana_cost":"{W}{U}","cmc":2.0,"type_line":"Artifact — Equipment","oracle_text":"Equipped creature gets +0/+2 and has vigilance.\nWhenever equipped creature blocks a creature, that creature doesn't untap during its controller's next untap step.\nEquip {2}","colors":["U","W"],"color_identity":["U","W"],"keywords":["Equip"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"6d9aaa70-b2cc-424c-8095-a0b2fa272db3"},
{"name":"Icebreaker Kraken","mana_cost":"{10}{U}{U}","cmc":12.0,"type_line":"Snow Creature — Kraken","oracle_text":"Affinity for snow lands (This spell costs {1} less to cast for each snow land you control.)\nWhen this creature enters, artifacts and creatures target opponent controls don't untap during that player's next untap step.\nReturn three snow lands you control to their owner's hand: Return this creature to its owner's hand.","power":"8","toughness":"8","colors":["U"],"color_identity":["U"],"keywords":["Affinity"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"01590ff3-34fa-47aa-b5da-f0b8c1b031c6"},
{"name":"Scion of Stygia","mana_cost":"{2}{U}","cmc":3.0,"type_line":"Creature — Tiefling Shaman","oracle_text":"Flash\nCone of Cold — When this creature enters, choose target creature an opponent controls, then roll a d20.\n1—9 | Tap that creature.\n10—20 | Tap that creature. It doesn't untap during its controller's next untap step.","power":"2","toughness":"1","colors":["U"],"color_identity":["U"],"keywords":["Flash"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a73e1f0a-8895-4eb2-9780-94951a8f227b"},
{"name":"Kiora Bests the Sea God","mana_cost":"{5}{U}{U}","cmc":7.0,"type_line":"Enchantment — Saga","oracle_text":"(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI — Create an 8/8 blue Kraken creature token with hexproof.\nII — Tap all nonland permanents target opponent controls. They don't untap during their controller's next untap step.\nIII — Gain control of target permanent an opponent controls. Untap it.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"saga","legalities":{"commander":"legal"},"oracle_id":"84d0c616-2fce-47f4-bfdd-783741a63fd2"},
{"name":"Brine Elemental","mana_cost":"{4}{U}{U}","cmc":6.0,"type_line":"Creature — Elemental","oracle_text":"Morph {5}{U}{U} (You may cast this card face down as a 2/2 creature for {3}. Turn it face up any time for its morph cost.)\nWhen this creature is turned face up, each opponent skips their next untap step.","power":"5","toughness":"4","colors":["U"],"color_identity":["U"],"keywords":["Morph"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"0e7b02fd-f2a3-493c-939b-ff9bca337774"},
{"name":"Skyline Cascade","mana_cost":"","cmc":0.0,"type_line":"Land","oracle_text":"This land enters tapped.\nWhen this land enters, target creature an opponent controls doesn't untap during its controller's next untap step.\n{T}: Add {U}.","colors":[],"color_identity":["U"],"keywords":[],"produced_mana":["U"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"79301ae1-8c9c-4723-be21-dc27e1646f35"},
{"name":"Exhaustion","mana_cost":"{2}{U}","cmc":3.0,"type_line":"Sorcery","oracle_text":"Creatures and lands target opponent controls don't untap during their next untap step.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"0e7b9caf-8285-4386-98bc-9a809827f447"},
{"name":"Tangle","mana_cost":"{1}{G}","cmc":2.0,"type_line":"Instant","oracle_text":"Prevent all combat damage that would be dealt this turn.\nEach attacking creature doesn't untap during its controller's next untap step.","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f627e125-15af-4e53-b34e-82b60e4ec87b"},
{"name":"Lead Golem","mana_cost":"{5}","cmc":5.0,"type_line":"Artifact Creature — Golem","oracle_text":"Whenever this creature attacks, it doesn't untap during its controller's next untap step.","power":"3","toughness":"5","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"5810c1e2-5a36-4a87-be4e-890ba1627b46"},
{"name":"Spectral Force","mana_cost":"{3}{G}{G}","cmc":5.0,"type_line":"Creature — Elemental Spirit","oracle_text":"Trample\nWhenever this creature attacks, if defending player controls no black permanents, it doesn't untap during your next untap step.","power":"8","toughness":"8","colors":["G"],"color_identity":["G"],"keywords":["Trample"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"271bfde0-6a6f-4bc8-ac0e-d2eff6784463"},
{"name":"Deep Spawn","mana_cost":"{5}{U}{U}{U}","cmc":8.0,"type_line":"Creature — Homarid","oracle_text":"Trample\nAt the beginning of your upkeep, sacrifice this creature unless you mill two cards.\n{U}: This creature gains shroud until end of turn and doesn't untap during your next untap step. Tap this creature. (A creature with shroud can't be the target of spells or abilities.)","power":"6","toughness":"6","colors":["U"],"color_identity":["U"],"keywords":["Trample","Mill"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d1aba343-d85a-4829-bdfe-db31fcb3c320"},
{"name":"Avizoa","mana_cost":"{3}{U}","cmc":4.0,"type_line":"Creature — Jellyfish","oracle_text":"Flying\n{0}: This creature gets +2/+2 until end of turn. You skip your next untap step. Activate only once each turn.","power":"2","toughness":"2","colors":["U"],"color_identity":["U"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"91520db8-2d50-4c17-9f0e-2f92f63285f7"},
{"name":"Reveka, Wizard Savant","mana_cost":"{2}{U}{U}","cmc":4.0,"type_line":"Legendary Creature — Dwarf Wizard","oracle_text":"{T}: Reveka deals 2 damage to any target and doesn't untap during your next untap step.","power":"0","toughness":"1","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"7085d5c6-da96-465e-90cf-8469fcacb474"},
{"name":"Kabira Crossroads","mana_cost":"","cmc":0.0,"type_line":"Land","oracle_text":"This land enters tapped.\nWhen this land enters, you gain 2 life.\n{T}: Add {W}.","colors":[],"color_identity":["W"],"keywords":[],"produced_mana":["W"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"b3dbb16f-fa8f-4406-bcf3-e647e4337619"},
{"name":"Adventurer's Inn","mana_cost":"","cmc":0.0,"type_line":"Land — Town","oracle_text":"When this land enters, you gain 2 life.\n{T}: Add {C}.","colors":[],"color_identity":[],"keywords":[],"produced_mana":["C"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"232bd88c-ecdb-43dd-b34a-d381cb3bedf2"},
{"name":"Blighted Steppe","mana_cost":"","cmc":0.0,"type_line":"Land","oracle_text":"{T}: Add {C}.\n{3}{W}, {T}, Sacrifice this land: You gain 2 life for each creature you control.","colors":[],"color_identity":["W"],"keywords":[],"produced_mana":["C"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"db16a2fb-dc42-4086-9928-52076043097f"},
{"name":"Tomb of the Spirit Dragon","mana_cost":"","cmc":0.0,"type_line":"Land","oracle_text":"{T}: Add {C}.\n{2}, {T}: You gain 1 life for each colorless creature you control.","colors":[],"color_identity":[],"keywords":[],"produced_mana":["C"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"22f6391e-2634-440f-af1b-9581d1bff818"},
{"name":"Brokers Hideout","mana_cost":"","cmc":0.0,"type_line":"Land","oracle_text":"When this land enters, sacrifice it. When you do, search your library for a basic Forest, Plains, or Island card, put it onto the battlefield tapped, then shuffle and you gain 1 life.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"bd002797-a545-4bee-88bf-b878436e7cca"},
{"name":"Grove of the Burnwillows","mana_cost":"","cmc":0.0,"type_line":"Land","oracle_text":"{T}: Add {C}.\n{T}: Add {R} or {G}. Each opponent gains 1 life.","colors":[],"color_identity":["G","R"],"keywords":[],"produced_mana":["C","G","R"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d33c3fbb-8306-4c2d-b0dd-88f12639da94"},
{"name":"Gravebane Zombie","mana_cost":"{3}{B}","cmc":4.0,"type_line":"Creature — Zombie","oracle_text":"If this creature would die, put it on top of its owner's library instead.","power":"3","toughness":"2","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d04a836b-7e42-424d-9600-42a40d0dfccd"},
{"name":"Nissa's Chosen","mana_cost":"{G}{G}","cmc":2.0,"type_line":"Creature — Elf Warrior","oracle_text":"If this creature would die, put it on the bottom of its owner's library instead.","power":"2","toughness":"3","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d14c9d2b-41c7-4c9a-a66a-cda34d29c7ba"},
{"name":"Darksteel Colossus","mana_cost":"{11}","cmc":11.0,"type_line":"Artifact Creature — Golem","oracle_text":"Trample (This creature can deal excess combat damage to the player or planeswalker it's attacking.)\nIndestructible (Damage and effects that say \"destroy\" don't destroy this creature.)\nIf Darksteel Colossus would be put into a graveyard from anywhere, reveal Darksteel Colossus and shuffle it into its owner's library instead.","power":"11","toughness":"11","colors":[],"color_identity":[],"keywords":["Indestructible","Trample"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"1b09d0cf-403c-4a15-aeee-602a1bdaf0c1"},
{"name":"Elixir of Immortality","mana_cost":"{1}","cmc":1.0,"type_line":"Artifact","oracle_text":"{2}, {T}: You gain 5 life. Shuffle this artifact and your graveyard into their owner's library.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"204b71fc-4d5f-40dd-903d-56c733171d84"},
{"name":"Fell Horseman // Deathly Ride","mana_cost":"{3}{B} // {1}{B}","cmc":4.0,"type_line":"Creature — Zombie Knight // Sorcery — Adventure","power":"3","toughness":"3","card_faces":[{"name":"Fell Horseman","mana_cost":"{3}{B}","type_line":"Creature — Zombie Knight","oracle_text":"When this creature dies, put it on the bottom of its owner's library.","power":"3","toughness":"3"},{"name":"Deathly Ride","mana_cost":"{1}{B}","type_line":"Sorcery — Adventure","oracle_text":"Return target creature card from your graveyard to your hand. (Then exile this card. You may cast the creature later from exile.)"}],"colors":["B"],"color_identity":["B"],"keywords":[],"layout":"adventure","legalities":{"commander":"legal"},"oracle_id":"fab8d954-807b-426f-8057-99a5d2fec618"},
{"name":"Saiba Syphoner","mana_cost":"{2}{U}{U}","cmc":4.0,"type_line":"Creature — Human Ninja","oracle_text":"Flash\nThis spell costs {2} less to cast if there are no instant or sorcery cards in your hand.\nWhen this creature enters, return target instant or sorcery card from your graveyard to your hand.\nIf this creature would die, shuffle it into its owner's library instead.","power":"2","toughness":"2","colors":["U"],"color_identity":["U"],"keywords":["Flash"],"layout":"normal","legalities":{"commander":"not_legal"},"oracle_id":"d09aecc5-4f78-49f8-b503-677e84e36a6d"},
{"name":"Mortuary","mana_cost":"{3}{B}","cmc":4.0,"type_line":"Enchantment","oracle_text":"Whenever a creature is put into your graveyard from the battlefield, put that card on top of your library.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8bd2af55-5a48-4300-a893-ae6cd548db24"},
{"name":"Beacon of Unrest","mana_cost":"{3}{B}{B}","cmc":5.0,"type_line":"Sorcery","oracle_text":"Put target artifact or creature card from a graveyard onto the battlefield under your control. Shuffle Beacon of Unrest into its owner's library.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"aef874fa-93c0-4f86-8b0d-dc24ec51467d"},
{"name":"Planar Void","mana_cost":"{B}","cmc":1.0,"type_line":"Enchantment","oracle_text":"Whenever another card is put into a graveyard from anywhere, exile that card.","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"994e27e1-0bff-47c9-a1e6-b9e3ae4ffb1e"},
{"name":"Niv-Mizzet's Diary","mana_cost":"{3}{U}{R}","cmc":5.0,"type_line":"Artifact — Book","oracle_text":"Imprint — Whenever a player casts an instant or sorcery spell, exile it as it resolves.\nAt the beginning of your upkeep, you may copy an imprinted card and cast the copy without paying its mana cost. It can't cause you to take extra turns. Then, if there are three or more cards imprinted on this artifact, sacrifice it and create a token that's a copy of Niv-Mizzet, the Firemind.","colors":["R","U"],"color_identity":["R","U"],"keywords":["Imprint"],"layout":"normal","legalities":{"commander":"not_legal"},"oracle_id":"25b8f23b-9bea-4912-bd0a-88a1f8390bf4"},
{"name":"Tsabo's Web","mana_cost":"{2}","cmc":2.0,"type_line":"Artifact","oracle_text":"When this artifact enters, draw a card.\nEach land with an activated ability that isn't a mana ability doesn't untap during its controller's untap step.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"96a4e515-2b4e-4c2d-aa1a-963597484723"},
{"name":"Temporal Distortion","mana_cost":"{3}{U}{U}","cmc":5.0,"type_line":"Enchantment","oracle_text":"Whenever a creature or land becomes tapped, put an hourglass counter on it.\nEach permanent with an hourglass counter on it doesn't untap during its controller's untap step.\nAt the beginning of each player's upkeep, remove all hourglass counters from permanents that player controls.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"b0a16783-31c2-4b2a-835d-774dc385f99a"},
{"name":"Merchant Raiders","mana_cost":"{3}{U}","cmc":4.0,"type_line":"Creature — Human Pirate","oracle_text":"Whenever this creature or another Pirate you control enters, tap up to one target creature. That creature doesn't untap during its controller's untap step for as long as you control this creature.","power":"2","toughness":"4","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8b388331-eaa7-41aa-99de-4451e51cb221"},
{"name":"Samurai of the Pale Curtain","mana_cost":"{W}{W}","cmc":2.0,"type_line":"Creature — Fox Samurai","oracle_text":"Bushido 1 (Whenever this creature blocks or becomes blocked, it gets +1/+1 until end of turn.)\nIf a permanent would be put into a graveyard, exile it instead.","power":"2","toughness":"2","colors":["W"],"color_identity":["W"],"keywords":["Bushido"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"6df6e834-1917-4bf4-b0b7-09834bf90fb2"},
{"name":"Brittle Blast","mana_cost":"{2}{R}","cmc":3.0,"type_line":"Instant","oracle_text":"Creatures and planeswalkers your opponents control perpetually gain \"If this permanent would die, exile it instead.\" Brittle Blast deals 5 damage to target creature or planeswalker.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"not_legal"},"oracle_id":"4c095e91-b6ab-417f-94f3-684e64259f97"},
{"name":"Rod of Absorption","mana_cost":"{2}{U}","cmc":3.0,"type_line":"Artifact","oracle_text":"Whenever a player casts an instant or sorcery spell, exile it instead of putting it into a graveyard as it resolves.\n{X}, {T}, Sacrifice this artifact: You may cast any number of spells from among cards exiled with this artifact with total mana value X or less without paying their mana costs.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d32345c1-ed20-4bfc-a5fa-6ac7b99542ec"},
{"name":"Samite Alchemist","mana_cost":"{3}{W}","cmc":4.0,"type_line":"Creature — Human Cleric","oracle_text":"{W}{W}, {T}: Prevent the next 4 damage that would be dealt this turn to target creature you control. Tap that creature. It doesn't untap during your next untap step.","power":"0","toughness":"2","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"120b565a-e22b-4d5d-9841-b11750b4ee49"},
{"name":"Moss-Pit Skeleton","mana_cost":"{B}{G}","cmc":2.0,"type_line":"Creature — Plant Skeleton","oracle_text":"Kicker {3} (You may pay an additional {3} as you cast this spell.)\nIf this creature was kicked, it enters with three +1/+1 counters on it.\nWhenever one or more +1/+1 counters are put on a creature you control, if this card is in your graveyard, you may put this card on top of your library.","power":"2","toughness":"2","colors":["B","G"],"color_identity":["B","G"],"keywords":["Kicker"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"edf0e7c0-d9a1-4d29-9cee-5267d3a3978f"}
]}"###;

fn index() -> &'static Index {
    static INDEX: OnceLock<Index> = OnceLock::new();
    INDEX.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("cardgen-adv-roles-rulings-2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("oracle.json"), ORACLE).unwrap();
        let index = Index::load(&dir.join("oracle.json")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        index
    })
}

fn card(name: &str) -> &'static Card {
    let found = index().cards.iter().find(|c| c.raw.name == name || c.raw.name.starts_with(&format!("{name} // ")));
    found.unwrap_or_else(|| panic!("no card {name}"))
}

fn classifier() -> &'static Classifier {
    static CLASSIFIER: OnceLock<Classifier> = OnceLock::new();
    CLASSIFIER.get_or_init(|| Classifier::new().unwrap())
}

fn classify(name: &str) -> Assignment {
    classifier().classify(card(name)).unwrap()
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

#[test]
fn near_misses_of_ruling_16() {
    check(&[
        // Opponents' or everyone's cards, for as long as the permanent stays; riders do not change that.
        ("Stone of Erech", "gy-hate", ""),
        ("Ravenous Slime", "gy-hate counters", ""),
        ("Head of the Hunt", "gy-hate tokens", ""),
        ("Vren, the Relentless", "gy-hate tokens", ""),
        ("The Darkness Crystal", "gy-hate ramp", ""),
        ("Valentin, Dean of the Vein", "gy-hate tokens", ""),
        ("Dryad Militant", "gy-hate", ""),
        // Only your own cards.
        ("Emet-Selch, Unsundered", "", "gy-hate"),
        ("Necrodominance", "", "gy-hate"),
        ("Yawgmoth's Agenda", "", "gy-hate"),
        // The card itself, or only a card this one brought back.
        ("Baithook Angler", "", "gy-hate"),
        ("Gloomshrieker", "", "gy-hate"),
        ("Can't Stay Away", "reanimate", "gy-hate"),
        ("Geth, Thane of Contracts", "", "gy-hate"),
        ("Realmbreaker, the Invasion Tree", "", "gy-hate"),
        // One turn, a countered spell, or only creatures it damaged.
        ("Malicious Eclipse", "wipe", "gy-hate"),
        ("Cosmic Intervention", "", "gy-hate"),
        ("Dissipate", "counter", "gy-hate"),
        ("Kumano's Pupils", "", "gy-hate"),
        ("The War Doctor", "", "gy-hate"),
    ]);
}

#[test]
fn near_misses_of_ruling_17() {
    check(&[
        // Its own entry only: a drawback.
        ("Primeval Spawn", "", "stax removal"),
        // "If it wasn't cast" on a trigger exiles nothing.
        ("Rapid Augmenter", "counters", "stax removal"),
    ]);
}

#[test]
fn near_misses_of_ruling_18() {
    check(&[
        // A reflexive or conditional freeze behind a trigger that happens again, and loyalty abilities.
        ("Imoen, Wily Trickster", "stax", ""),
        ("Quiet Contemplation", "stax", ""),
        ("Guardian of Tazeem", "stax", ""),
        ("Entangling Trap", "stax", ""),
        ("Winter's Night", "stax", ""),
        ("Tamiyo, Field Researcher", "stax", ""),
        ("Dovin, Architect of Law", "stax", ""),
        ("Shield of the Righteous", "stax", ""),
        // Once: an entry, a Saga chapter, turning face up, a death.
        ("Icebreaker Kraken", "", "stax"),
        ("Scion of Stygia", "", "stax"),
        ("Kiora Bests the Sea God", "", "stax"),
        ("Brine Elemental", "", "stax"),
        ("Skyline Cascade", "", "stax"),
        // Spells.
        ("Exhaustion", "", "stax"),
        ("Tangle", "", "stax"),
        // Drawbacks on the card or on you.
        ("Lead Golem", "", "stax"),
        ("Spectral Force", "", "stax"),
        ("Deep Spawn", "", "stax"),
        ("Avizoa", "", "stax"),
        ("Reveka, Wizard Savant", "", "stax"),
    ]);
}

#[test]
fn near_misses_of_ruling_19() {
    check(&[
        ("Kabira Crossroads", "lifegain", ""),
        ("Adventurer's Inn", "lifegain", ""),
        ("Blighted Steppe", "lifegain", ""),
        ("Tomb of the Spirit Dragon", "lifegain", ""),
        // One life as it enters (through the search), and only opponents' life.
        ("Brokers Hideout", "fixing", "lifegain"),
        ("Grove of the Burnwillows", "fixing", "lifegain"),
    ]);
}

#[test]
fn near_misses_of_ruling_20() {
    check(&[
        ("Gravebane Zombie", "", "recursion"),
        ("Nissa's Chosen", "", "recursion"),
        ("Darksteel Colossus", "", "recursion"),
        // The card goes back too, but so do others, or another line returns them.
        ("Elixir of Immortality", "recursion lifegain", ""),
        ("Fell Horseman", "recursion", ""),
        ("Saiba Syphoner", "recursion", ""),
        ("Mortuary", "recursion", ""),
        ("Beacon of Unrest", "reanimate", ""),
    ]);
}

/// The new patterns on real lines repeated up to the 2,048-byte cap: no backtrack error, no hang.
#[test]
fn long_lines_do_not_exhaust_the_new_patterns() {
    for (name, line) in [
        ("Stone of Erech", 0),
        ("Samurai of the Pale Curtain", 1),
        ("Brittle Blast", 0),
        ("Rod of Absorption", 0),
        ("Primeval Spawn", 1),
        ("Imoen, Wily Trickster", 1),
        ("Samite Alchemist", 0),
        ("Lead Golem", 0),
        ("Moss-Pit Skeleton", 2),
        ("Saiba Syphoner", 3),
    ] {
        let text = card(name).lines()[line].1.to_string();
        // Once as written, once without the full stops that end most of the patterns' runs.
        for unit in [format!("{text} "), format!("{} ", text.replace('.', ""))] {
            let row = serde_json::json!({
                "name": name,
                "type_line": card(name).raw.type_line,
                "oracle_text": unit.repeat(2048 / unit.len()),
            });
            let c = Card::new(serde_json::from_value(row).unwrap());
            let start = std::time::Instant::now();
            let a = classifier().classify(&c).unwrap();
            assert!(!a.route.contains(&RouteReason::RegexError), "{name}: {a:?}");
            assert!(start.elapsed().as_secs() < 10, "{name}: {:?}", start.elapsed());
        }
    }
}

/// FAILS (the parent too). Ruling 16: "whenever another card is put into a graveyard from anywhere, exile that card" keeps
/// every graveyard empty for as long as Planar Void stays, yet the card has no role at all: only the wording "if ... would
/// ..., exile it instead" is read.
#[test]
#[ignore = "KNOWN GAP (before rulings 15 to 20 too): a trigger that exiles what reaches a graveyard is not read as gy-hate"]
fn fails_ruling_16_planar_void_has_no_role() {
    check(&[("Planar Void", "gy-hate", "")]);
}

/// FAILS (the parent too). Ruling 16: Niv-Mizzet's Diary is River Song's Diary without the words "instead of putting it into
/// a graveyard" ("exile it as it resolves"), so it is missed; `single-removal` reads the same line as removal. The card is
/// not legal in Commander.
#[test]
#[ignore = "KNOWN GAP (before rulings 15 to 20 too): \"exile it as it resolves\" is not read as gy-hate"]
fn fails_ruling_16_exile_as_it_resolves() {
    check(&[("Niv-Mizzet's Diary", "gy-hate", "removal")]);
}

/// FAILS (the parent too). Ruling 10: "repeatable or standing locks" are `stax`. The first two are standing locks on lands
/// and creatures. Merchant Raiders repeats a freeze that lasts as long as it stays: longer than the one-turn freezes that
/// ruling 18 now tags, yet all three cards have no role.
#[test]
#[ignore = "KNOWN GAP (before rulings 15 to 20 too): three standing or repeatable lock wordings are not read as stax"]
fn fails_ruling_10_standing_and_repeatable_locks_without_a_role() {
    check(&[("Tsabo's Web", "stax", ""), ("Temporal Distortion", "stax", ""), ("Merchant Raiders", "stax", "")]);
}
