//! JD's second rulings on the card roles (2026-12-23), 15 to 20. Every row is a real card with its real Oracle text.
//! Rulings 16 to 20 are wording rules; ruling 15 is four hand patches.

use cardgen::knowledge::{Card, Index};
use cardgen::roles::{Assignment, Classifier};
use std::sync::OnceLock;

const ORACLE: &str = r###"{"meta":{"schema":1,"bulk_updated_at":"2026-12-23T10:02:00+00:00"},"cards":[
{"name":"Kalitas, Traitor of Ghet","mana_cost":"{2}{B}{B}","cmc":4.0,"type_line":"Legendary Creature — Vampire Warrior","oracle_text":"Lifelink\nIf a nontoken creature an opponent controls would die, instead exile that card and create a 2/2 black Zombie creature token.\n{2}{B}, Sacrifice another Vampire or Zombie: Put two +1/+1 counters on Kalitas.","power":"3","toughness":"4","colors":["B"],"color_identity":["B"],"keywords":["Lifelink"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"e1cfd1cb-44a5-429f-a5c1-e6d29bad1c71"},
{"name":"Anafenza, the Foremost","mana_cost":"{W}{B}{G}","cmc":3.0,"type_line":"Legendary Creature — Human Soldier","oracle_text":"Whenever Anafenza attacks, put a +1/+1 counter on another target tapped creature you control.\nIf a nontoken creature an opponent owns would die or a creature card not on the battlefield would be put into an opponent's graveyard, exile that card instead.","power":"4","toughness":"4","colors":["B","G","W"],"color_identity":["B","G","W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"ebfafabc-5255-4024-be59-7403bdb16ee4"},
{"name":"Samurai of the Pale Curtain","mana_cost":"{W}{W}","cmc":2.0,"type_line":"Creature — Fox Samurai","oracle_text":"Bushido 1 (Whenever this creature blocks or becomes blocked, it gets +1/+1 until end of turn.)\nIf a permanent would be put into a graveyard, exile it instead.","power":"2","toughness":"2","colors":["W"],"color_identity":["W"],"keywords":["Bushido"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"6df6e834-1917-4bf4-b0b7-09834bf90fb2"},
{"name":"Valgavoth, Terror Eater","mana_cost":"{6}{B}{B}{B}","cmc":9.0,"type_line":"Legendary Creature — Elder Demon","oracle_text":"Flying, lifelink\nWard—Sacrifice three nonland permanents.\nIf a card you didn't control would be put into an opponent's graveyard from anywhere, exile it instead.\nDuring your turn, you may play cards exiled with Valgavoth. If you cast a spell this way, pay life equal to its mana value rather than pay its mana cost.","power":"9","toughness":"9","colors":["B"],"color_identity":["B"],"keywords":["Flying","Lifelink","Ward"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"cae3ec72-436d-4086-9dcb-17b3d92ad5c4"},
{"name":"Void Maw","mana_cost":"{4}{B}{B}","cmc":6.0,"type_line":"Creature — Horror","oracle_text":"Trample\nIf another creature would die, exile it instead.\nPut a card exiled with this creature into its owner's graveyard: This creature gets +2/+2 until end of turn.","power":"4","toughness":"5","colors":["B"],"color_identity":["B"],"keywords":["Trample"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"ad2a1b07-58f5-44c2-92e0-464ea2d45e7e"},
{"name":"Rayami, First of the Fallen","mana_cost":"{1}{B}{G}{U}","cmc":4.0,"type_line":"Legendary Creature — Vampire","oracle_text":"If a nontoken creature would die, exile that card with a blood counter on it instead.\nAs long as an exiled creature card with a blood counter on it has flying, Rayami has flying. The same is true for first strike, double strike, deathtouch, haste, hexproof, indestructible, lifelink, menace, protection, reach, trample, and vigilance.","power":"5","toughness":"4","colors":["B","G","U"],"color_identity":["B","G","U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f196ae91-be5c-461b-a69f-aecb538923b4"},
{"name":"Draugr Necromancer","mana_cost":"{3}{B}","cmc":4.0,"type_line":"Snow Creature — Zombie Cleric","oracle_text":"If a nontoken creature an opponent controls would die, exile that card with an ice counter on it instead.\nYou may cast spells from among cards in exile your opponents own with ice counters on them, and you may spend mana from snow sources as though it were mana of any color to cast those spells.","power":"4","toughness":"4","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"ccdf3399-b836-47ab-802d-af5a9c24d759"},
{"name":"Rod of Absorption","mana_cost":"{2}{U}","cmc":3.0,"type_line":"Artifact","oracle_text":"Whenever a player casts an instant or sorcery spell, exile it instead of putting it into a graveyard as it resolves.\n{X}, {T}, Sacrifice this artifact: You may cast any number of spells from among cards exiled with this artifact with total mana value X or less without paying their mana costs.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d32345c1-ed20-4bfc-a5fa-6ac7b99542ec"},
{"name":"River Song's Diary","mana_cost":"{3}","cmc":3.0,"type_line":"Artifact — Book","oracle_text":"Imprint — Whenever a player casts an instant or sorcery spell from their hand, exile it instead of putting it into a graveyard as it resolves.\nAt the beginning of your upkeep, if there are four or more cards exiled with this artifact, choose one of them at random. You may cast it without paying its mana cost.","colors":[],"color_identity":[],"keywords":["Imprint"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"60a63eb4-b0f7-4930-9bf6-afd42261d4d0"},
{"name":"Brittle Blast","mana_cost":"{2}{R}","cmc":3.0,"type_line":"Instant","oracle_text":"Creatures and planeswalkers your opponents control perpetually gain \"If this permanent would die, exile it instead.\" Brittle Blast deals 5 damage to target creature or planeswalker.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"not_legal"},"oracle_id":"4c095e91-b6ab-417f-94f3-684e64259f97"},
{"name":"Anger of the Gods","mana_cost":"{1}{R}{R}","cmc":3.0,"type_line":"Sorcery","oracle_text":"Anger of the Gods deals 3 damage to each creature. If a creature dealt damage this way would die this turn, exile it instead.","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"3a7fe095-8278-4b1d-bec4-19b35bdcdd1b"},
{"name":"Frostwielder","mana_cost":"{2}{R}{R}","cmc":4.0,"type_line":"Creature — Human Shaman","oracle_text":"If a creature dealt damage by this creature this turn would die, exile it instead.\n{T}: This creature deals 1 damage to any target.","power":"1","toughness":"2","colors":["R"],"color_identity":["R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f895ec2e-7481-4280-a5c0-38b58c440faf"},
{"name":"Torch the Tower","mana_cost":"{R}","cmc":1.0,"type_line":"Instant","oracle_text":"Bargain (You may sacrifice an artifact, enchantment, or token as you cast this spell.)\nTorch the Tower deals 2 damage to target creature or planeswalker. If this spell was bargained, instead it deals 3 damage to that permanent and you scry 1.\nIf a permanent dealt damage by Torch the Tower would die this turn, exile it instead.","colors":["R"],"color_identity":["R"],"keywords":["Bargain","Scry"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"10d33e95-3e5d-447e-ba4a-acd3c33b4045"},
{"name":"Darigaaz Reincarnated","mana_cost":"{4}{B}{R}{G}","cmc":7.0,"type_line":"Legendary Creature — Dragon","oracle_text":"Flying, trample, haste\nIf Darigaaz would die, instead exile it with three egg counters on it.\nAt the beginning of your upkeep, if this card is exiled with an egg counter on it, remove an egg counter from it. Then if this card has no egg counters on it, return it to the battlefield.","power":"7","toughness":"7","colors":["B","G","R"],"color_identity":["B","G","R"],"keywords":["Flying","Haste","Trample"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"c2f42c67-ff88-4248-bfa5-79a18c6473d5"},
{"name":"Ugin's Nexus","mana_cost":"{5}","cmc":5.0,"type_line":"Legendary Artifact","oracle_text":"If a player would begin an extra turn, that player skips that turn instead.\nIf Ugin's Nexus would be put into a graveyard from the battlefield, instead exile it and take an extra turn after this one.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"fe2afa18-54d0-4595-af27-256398793a42"},
{"name":"Abandoned Sarcophagus","mana_cost":"{3}","cmc":3.0,"type_line":"Artifact","oracle_text":"You may cast spells that have a cycling ability from your graveyard.\nIf a card that has a cycling ability would be put into your graveyard from anywhere and it wasn't cycled, exile it instead.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a051dee0-60c8-4f58-84cb-55460c097115"},
{"name":"Lorcan, Warlock Collector","mana_cost":"{5}{B}{B}","cmc":7.0,"type_line":"Legendary Creature — Devil","oracle_text":"Flying\nWhenever a creature card is put into an opponent's graveyard from anywhere, you may pay life equal to its mana value. If you do, put it onto the battlefield under your control. It's a Warlock in addition to its other types.\nIf a Warlock you control would die, exile it instead.","power":"6","toughness":"6","colors":["B"],"color_identity":["B"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"6c87c261-00a8-46f2-92c8-42009a0a2faf"},
{"name":"Gandalf of the Secret Fire","mana_cost":"{1}{U}{R}{W}","cmc":4.0,"type_line":"Legendary Creature — Avatar Wizard","oracle_text":"Whenever you cast an instant or sorcery spell from your hand during an opponent's turn, exile that card with three time counters on it instead of putting it into your graveyard as it resolves. Then if the exiled card doesn't have suspend, it gains suspend. (At the beginning of your upkeep, remove a time counter. When the last is removed, you may play it without paying its mana cost.)","power":"3","toughness":"4","colors":["R","U","W"],"color_identity":["R","U","W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"cbad35cd-9026-43ea-8333-94f3b34459e3"},
{"name":"Feather, the Redeemed","mana_cost":"{R}{W}{W}","cmc":3.0,"type_line":"Legendary Creature — Angel","oracle_text":"Flying\nWhenever you cast an instant or sorcery spell that targets a creature you control, exile that card instead of putting it into your graveyard as it resolves. If you do, return it to your hand at the beginning of the next end step.","power":"3","toughness":"4","colors":["R","W"],"color_identity":["R","W"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"aa219936-661b-4ccb-8741-78b70cff2b1a"},
{"name":"Arcane Heist","mana_cost":"{2}{U}{U}","cmc":4.0,"type_line":"Sorcery","oracle_text":"You may cast target instant or sorcery card from an opponent's graveyard without paying its mana cost. If that spell would be put into their graveyard, exile it instead.\nCipher (Then you may exile this spell card encoded on a creature you control. Whenever that creature deals combat damage to a player, its controller may cast a copy of the encoded card without paying its mana cost.)","colors":["U"],"color_identity":["U"],"keywords":["Cipher"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"839748e7-ccb4-421e-9626-b6d8be9390ab"},
{"name":"Eater of the Dead","mana_cost":"{4}{B}","cmc":5.0,"type_line":"Creature — Horror","oracle_text":"{0}: If this creature is tapped, exile target creature card from a graveyard and untap this creature.","power":"3","toughness":"4","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"3c414ace-fd04-4fac-9379-24f5910f20e4"},
{"name":"Veteran Survivor","mana_cost":"{W}","cmc":1.0,"type_line":"Creature — Human Survivor","oracle_text":"Survival — At the beginning of your second main phase, if this creature is tapped, exile up to one target card from a graveyard.\nAs long as there are three or more cards exiled with this creature, it gets +3/+3 and has hexproof. (It can't be the target of spells or abilities your opponents control.)","power":"2","toughness":"1","colors":["W"],"color_identity":["W"],"keywords":["Survival"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"cc5b1276-d13e-4392-988d-1315bc90a9b1"},
{"name":"Containment Priest","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Creature — Human Cleric","oracle_text":"Flash\nIf a nontoken creature would enter and it wasn't cast, exile it instead.","power":"2","toughness":"2","colors":["W"],"color_identity":["W"],"keywords":["Flash"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8a76a9b9-3127-45fe-b20f-a8f643276281"},
{"name":"Hallowed Moonlight","mana_cost":"{1}{W}","cmc":2.0,"type_line":"Instant","oracle_text":"Until end of turn, if a creature would enter and it wasn't cast, exile it instead.\nDraw a card.","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"e9541db2-2874-4307-b896-c403f6d82e68"},
{"name":"Mistcaller","mana_cost":"{U}","cmc":1.0,"type_line":"Creature — Merfolk Wizard","oracle_text":"Sacrifice this creature: Until end of turn, if a nontoken creature would enter and it wasn't cast, exile it instead.","power":"1","toughness":"1","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"808d5a67-8c38-42f5-9413-8771d8b4ae38"},
{"name":"Frost Titan","mana_cost":"{4}{U}{U}","cmc":6.0,"type_line":"Creature — Giant","oracle_text":"Whenever this creature becomes the target of a spell or ability an opponent controls, counter that spell or ability unless its controller pays {2}.\nWhenever this creature enters or attacks, tap target permanent. It doesn't untap during its controller's next untap step.","power":"6","toughness":"6","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"4c5a2443-a038-44d3-83a4-5e9a6db7b1a7"},
{"name":"Barl's Cage","mana_cost":"{4}","cmc":4.0,"type_line":"Artifact","oracle_text":"{3}: Target creature doesn't untap during its controller's next untap step.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"eb260cd3-9060-4a5e-bc60-a8ca13d542cc"},
{"name":"Wall of Frost","mana_cost":"{1}{U}{U}","cmc":3.0,"type_line":"Creature — Wall","oracle_text":"Defender\nWhenever this creature blocks a creature, that creature doesn't untap during its controller's next untap step.","power":"0","toughness":"7","colors":["U"],"color_identity":["U"],"keywords":["Defender"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"741e4f32-0587-40fa-a73d-5bcf66b52348"},
{"name":"Kefnet's Monument","mana_cost":"{3}","cmc":3.0,"type_line":"Legendary Artifact","oracle_text":"Blue creature spells you cast cost {1} less to cast.\nWhenever you cast a creature spell, target creature an opponent controls doesn't untap during its controller's next untap step.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"b6294891-79e6-4f2a-a82d-6cffce968356"},
{"name":"Tamiyo, the Moon Sage","mana_cost":"{3}{U}{U}","cmc":5.0,"type_line":"Legendary Planeswalker — Tamiyo","oracle_text":"+1: Tap target permanent. It doesn't untap during its controller's next untap step.\n−2: Draw a card for each tapped creature target player controls.\n−8: You get an emblem with \"You have no maximum hand size\" and \"Whenever a card is put into your graveyard from anywhere, you may return it to your hand.\"","loyalty":"4","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f88be051-36ae-407e-bd5a-2b029c26414e"},
{"name":"Shisato, Whispering Hunter","mana_cost":"{3}{G}","cmc":4.0,"type_line":"Legendary Creature — Snake Warrior","oracle_text":"At the beginning of your upkeep, sacrifice a Snake.\nWhenever Shisato deals combat damage to a player, that player skips their next untap step.","power":"2","toughness":"2","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"8658cd14-6826-4308-b6ce-fcfd8f2e17ed"},
{"name":"Mesmerizing Benthid","mana_cost":"{3}{U}{U}","cmc":5.0,"type_line":"Creature — Octopus","oracle_text":"When this creature enters, create two 0/2 blue Illusion creature tokens with \"Whenever this token blocks a creature, that creature doesn't untap during its controller's next untap step.\"\nThis creature has hexproof as long as you control an Illusion.","power":"4","toughness":"5","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f36d3d87-5596-4c26-b8d0-f2979a166b57"},
{"name":"Dreamshackle Geist","mana_cost":"{1}{U}{U}","cmc":3.0,"type_line":"Creature — Spirit","oracle_text":"Flying\nAt the beginning of combat on your turn, choose up to one —\n• Tap target creature.\n• Target creature doesn't untap during its controller's next untap step.","power":"3","toughness":"1","colors":["U"],"color_identity":["U"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"aa40d270-63d7-4022-ade9-67c1ab65ef70"},
{"name":"Lorthos, the Tidemaker","mana_cost":"{5}{U}{U}{U}","cmc":8.0,"type_line":"Legendary Creature — Octopus","oracle_text":"Whenever Lorthos attacks, you may pay {8}. If you do, tap up to eight target permanents. Those permanents don't untap during their controllers' next untap steps.","power":"8","toughness":"8","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d9fd4ff3-5ada-40f4-b949-6fe65624a0c4"},
{"name":"Joven's Ferrets","mana_cost":"{G}","cmc":1.0,"type_line":"Creature — Ferret","oracle_text":"Whenever this creature attacks, it gets +0/+2 until end of turn.\nAt end of combat, tap all creatures that blocked this creature this turn. They don't untap during their controller's next untap step.","power":"1","toughness":"1","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d2817b5f-f7a2-4254-a00f-e2e45d7a8cc0"},
{"name":"Archipelagore","mana_cost":"{5}{U}{U}","cmc":7.0,"type_line":"Creature — Leviathan","oracle_text":"Mutate {5}{U} (If you cast this spell for its mutate cost, put it over or under target non-Human creature you own. They mutate into the creature on top plus all abilities from under it.)\nWhenever this creature mutates, tap up to X target creatures, where X is the number of times this creature has mutated. Those creatures don't untap during their controller's next untap step.","power":"7","toughness":"7","colors":["U"],"color_identity":["U"],"keywords":["Mutate"],"layout":"mutate","legalities":{"commander":"legal"},"oracle_id":"ae1df2ad-f34c-4569-92f2-98be776c612d"},
{"name":"Vorinclex, Voice of Hunger","mana_cost":"{6}{G}{G}","cmc":8.0,"type_line":"Legendary Creature — Phyrexian Praetor","oracle_text":"Trample\nWhenever you tap a land for mana, add one mana of any type that land produced.\nWhenever an opponent taps a land for mana, that land doesn't untap during its controller's next untap step.","power":"7","toughness":"6","colors":["G"],"color_identity":["G"],"keywords":["Trample"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"dbf0ad03-ab31-49d2-89b1-05b45948a61f"},
{"name":"Frost Breath","mana_cost":"{2}{U}","cmc":3.0,"type_line":"Instant","oracle_text":"Tap up to two target creatures. Those creatures don't untap during their controller's next untap step.","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"382097b3-f753-493c-bde4-101c0538feb4"},
{"name":"Abominable Treefolk","mana_cost":"{2}{G}{U}","cmc":4.0,"type_line":"Snow Creature — Treefolk","oracle_text":"Trample\nAbominable Treefolk's power and toughness are each equal to the number of snow permanents you control.\nWhen this creature enters, tap target creature an opponent controls. That creature doesn't untap during its controller's next untap step.","power":"*","toughness":"*","colors":["G","U"],"color_identity":["G","U"],"keywords":["Trample"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"9d341ed4-4f9b-40df-9bd9-3bfeaf0fe595"},
{"name":"Chillbringer","mana_cost":"{4}{U}","cmc":5.0,"type_line":"Creature — Elemental","oracle_text":"Flying\nWhen this creature enters, tap target creature an opponent controls. It doesn't untap during its controller's next untap step.","power":"3","toughness":"3","colors":["U"],"color_identity":["U"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"604d2a0e-224c-4a7b-aabf-033e7dcee3f2"},
{"name":"Yosei, the Morning Star","mana_cost":"{4}{W}{W}","cmc":6.0,"type_line":"Legendary Creature — Dragon Spirit","oracle_text":"Flying\nWhen Yosei dies, target player skips their next untap step. Tap up to five target permanents that player controls.","power":"5","toughness":"5","colors":["W"],"color_identity":["W"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"5c2d0ead-8bfc-4ca7-9b38-2fc07af1c1d5"},
{"name":"Sleeper Dart","mana_cost":"{2}","cmc":2.0,"type_line":"Artifact","oracle_text":"When this artifact enters, draw a card.\n{T}, Sacrifice this artifact: Target creature doesn't untap during its controller's next untap step.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"1f1b6130-3f18-4989-922b-438e41d683da"},
{"name":"Saiba Trespassers","mana_cost":"{4}{U}","cmc":5.0,"type_line":"Artifact Creature — Moonfolk Rogue","oracle_text":"Channel — {3}{U}, Discard this card: Tap up to two target creatures you don't control. Those creatures don't untap during their controller's next untap step.","power":"3","toughness":"5","colors":["U"],"color_identity":["U"],"keywords":["Channel"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d5cdfa86-a234-4ddd-bfa0-4a3bc51eebce"},
{"name":"Apes of Rath","mana_cost":"{2}{G}{G}","cmc":4.0,"type_line":"Creature — Ape","oracle_text":"Whenever this creature attacks, it doesn't untap during its controller's next untap step.","power":"5","toughness":"4","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"b52f5850-f1aa-412a-bae9-2ce76c287188"},
{"name":"Cinder Marsh","mana_cost":"","cmc":0.0,"type_line":"Land","oracle_text":"{T}: Add {C}.\n{T}: Add {B} or {R}. This land doesn't untap during your next untap step.","colors":[],"color_identity":["B","R"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"6f8cc374-e76c-4bfa-bf20-28dea0bfefbe"},
{"name":"Stitcher's Graft","mana_cost":"{1}","cmc":1.0,"type_line":"Artifact — Equipment","oracle_text":"Equipped creature gets +3/+3.\nWhenever equipped creature attacks, it doesn't untap during its controller's next untap step.\nWhenever this Equipment becomes unattached from a permanent, sacrifice that permanent.\nEquip {2}","colors":[],"color_identity":[],"keywords":["Equip"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"2b73a5ec-c52e-4074-a7cb-78d6eb2adef0"},
{"name":"Samite Alchemist","mana_cost":"{3}{W}","cmc":4.0,"type_line":"Creature — Human Cleric","oracle_text":"{W}{W}, {T}: Prevent the next 4 damage that would be dealt this turn to target creature you control. Tap that creature. It doesn't untap during your next untap step.","power":"0","toughness":"2","colors":["W"],"color_identity":["W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"120b565a-e22b-4d5d-9841-b11750b4ee49"},
{"name":"Radiant Fountain","mana_cost":"","cmc":0.0,"type_line":"Land","oracle_text":"When this land enters, you gain 2 life.\n{T}: Add {C}.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"6db442e5-fbcc-4456-a4c5-bea1aee3fc8e"},
{"name":"Glimmerpost","mana_cost":"","cmc":0.0,"type_line":"Land — Locus","oracle_text":"When this land enters, you gain 1 life for each Locus on the battlefield.\n{T}: Add {C}.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"92c9aad6-35ec-425d-be7d-393328992820"},
{"name":"Plaza of Harmony","mana_cost":"","cmc":0.0,"type_line":"Land","oracle_text":"When this land enters, if you control two or more Gates, you gain 3 life.\n{T}: Add {C}.\n{T}: Add one mana of any type that a Gate you control could produce.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"5ff1d6d8-8cea-4a25-90d9-b575f4c99bc8"},
{"name":"Scoured Barrens","mana_cost":"","cmc":0.0,"type_line":"Land","oracle_text":"This land enters tapped.\nWhen this land enters, you gain 1 life.\n{T}: Add {W} or {B}.","colors":[],"color_identity":["B","W"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"d37f858e-03c8-4594-9b92-cd03699a1591"},
{"name":"Gate Colossus","mana_cost":"{8}","cmc":8.0,"type_line":"Artifact Creature — Construct","oracle_text":"Affinity for Gates (This spell costs {1} less to cast for each Gate you control.)\nThis creature can't be blocked by creatures with power 2 or less.\nWhenever a Gate you control enters, you may put this card from your graveyard on top of your library.","power":"8","toughness":"8","colors":[],"color_identity":[],"keywords":["Affinity"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"386c5895-9713-4c28-9ba8-8ca0caa06c13"},
{"name":"Bookwurm","mana_cost":"{7}{G}","cmc":8.0,"type_line":"Creature — Wurm","oracle_text":"Trample\nWhen this creature enters, you gain 3 life and draw a card.\n{2}{G}: Put this card from your graveyard into your library third from the top.","power":"7","toughness":"7","colors":["G"],"color_identity":["G"],"keywords":["Trample"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"ce77fff1-32f8-4a55-9124-b1dafe95840d"},
{"name":"Moss-Pit Skeleton","mana_cost":"{B}{G}","cmc":2.0,"type_line":"Creature — Plant Skeleton","oracle_text":"Kicker {3} (You may pay an additional {3} as you cast this spell.)\nIf this creature was kicked, it enters with three +1/+1 counters on it.\nWhenever one or more +1/+1 counters are put on a creature you control, if this card is in your graveyard, you may put this card on top of your library.","power":"2","toughness":"2","colors":["B","G"],"color_identity":["B","G"],"keywords":["Kicker"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"edf0e7c0-d9a1-4d29-9cee-5267d3a3978f"},
{"name":"Guan Yu, Sainted Warrior","mana_cost":"{3}{W}{W}","cmc":5.0,"type_line":"Legendary Creature — Human Soldier Warrior","oracle_text":"Horsemanship (This creature can't be blocked except by creatures with horsemanship.)\nWhen Guan Yu is put into your graveyard from the battlefield, you may shuffle Guan Yu into your library.","power":"3","toughness":"5","colors":["W"],"color_identity":["W"],"keywords":["Horsemanship"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f7ee3935-4510-485a-a863-ac38dffa1908"},
{"name":"Screaming Swarm","mana_cost":"{5}{U}","cmc":6.0,"type_line":"Creature — Bird Horror","oracle_text":"Flying\nWhenever you attack with one or more creatures, target player mills that many cards. (To mill a card, a player puts the top card of their library into their graveyard.)\n{2}{U}: Put this card from your graveyard into your library second from the top.","power":"4","toughness":"4","colors":["U"],"color_identity":["U"],"keywords":["Flying","Mill"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"5ea5d171-a7b8-4269-9405-d2f4ccf0cbcb"},
{"name":"Enigma Sphinx","mana_cost":"{4}{W}{U}{B}","cmc":7.0,"type_line":"Artifact Creature — Sphinx","oracle_text":"Flying\nWhen this creature is put into your graveyard from the battlefield, put it into your library third from the top.\nCascade (When you cast this spell, exile cards from the top of your library until you exile a nonland card that costs less. You may cast it without paying its mana cost. Put the exiled cards on the bottom in a random order.)","power":"5","toughness":"4","colors":["B","U","W"],"color_identity":["B","U","W"],"keywords":["Cascade","Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"6fb84ecd-ab60-4c2c-987d-8a0749db5777"},
{"name":"Champion of Stray Souls","mana_cost":"{4}{B}{B}","cmc":6.0,"type_line":"Creature — Skeleton Warrior","oracle_text":"{3}{B}{B}, {T}, Sacrifice X other creatures: Return X target creature cards from your graveyard to the battlefield.\n{5}{B}{B}: Put this card from your graveyard on top of your library.","power":"4","toughness":"4","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"4edbaac4-dcb3-40b4-abd7-ff2683bd366d"},
{"name":"Academy Ruins","mana_cost":"","cmc":0.0,"type_line":"Legendary Land","oracle_text":"{T}: Add {C}.\n{1}{U}, {T}: Put target artifact card from your graveyard on top of your library.","colors":[],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a3da7d5b-2c2b-45fe-b9c5-413b8c8fc0a2"},
{"name":"Daniels, Temporal Agent","mana_cost":"{2}{B/G}{B/G}","cmc":4.0,"type_line":"Legendary Creature — Human Advisor","oracle_text":"When Daniels enters, return target creature card from your graveyard to your hand.\n{2}, Put this card from your graveyard on the bottom of your library: You gain 2 life.","power":"3","toughness":"1","colors":["B","G"],"color_identity":["B","G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"2e44a02f-af94-4696-b979-cdf68285c87a"},
{"name":"Seasons Past","mana_cost":"{4}{G}{G}","cmc":6.0,"type_line":"Sorcery","oracle_text":"Return any number of cards with different mana values from your graveyard to your hand. Put Seasons Past on the bottom of its owner's library.","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"c46738a4-e0d4-41dc-a20d-4800f00cea62"},
{"name":"Cathartic Parting","mana_cost":"{1}{G}","cmc":2.0,"type_line":"Sorcery","oracle_text":"The owner of target artifact or enchantment an opponent controls shuffles it into their library. You may shuffle up to four target cards from your graveyard into your library.","colors":["G"],"color_identity":["G"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"0ea80bd9-ab7e-4a8f-85b0-167fe7fae43a"},
{"name":"Zask, Skittering Swarmlord","mana_cost":"{3}{G}{G}","cmc":5.0,"type_line":"Legendary Creature — Insect","oracle_text":"You may play lands and cast Insect spells from your graveyard.\nWhenever another Insect you control dies, put it on the bottom of its owner's library, then mill two cards. (Put the top two cards of your library into your graveyard.)\n{1}{B/G}: Target Insect gets +1/+0 and gains deathtouch until end of turn. ({B/G} can be paid with either {B} or {G}.)","power":"5","toughness":"5","colors":["G"],"color_identity":["B","G"],"keywords":["Mill"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"3c4966b9-26f9-46ff-8d41-7fd01c70986d"}
]}"###;

fn card(name: &str) -> &'static Card {
    static INDEX: OnceLock<Index> = OnceLock::new();
    let index = INDEX.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("cardgen-roles-rulings-2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("oracle.json"), ORACLE).unwrap();
        let index = Index::load(&dir.join("oracle.json")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        index
    });
    let found = index.cards.iter().find(|c| c.raw.name == name || c.raw.name.starts_with(&format!("{name} // ")));
    found.unwrap_or_else(|| panic!("no card {name}"))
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

/// The roles one hand patch adds or removes.
fn patch(name: &str, key: &str) -> Vec<String> {
    let overrides: toml::Value =
        toml::from_str(include_str!("../../../../data/knowledge/roles_overrides.toml")).unwrap();
    let patches = overrides["patch"].as_array().unwrap();
    patches
        .iter()
        .filter(|p| p["name"].as_str() == Some(name))
        .filter_map(|p| p.get(key).and_then(toml::Value::as_array))
        .flatten()
        .filter_map(|r| r.as_str().map(str::to_string))
        .collect()
}

#[test]
fn ruling_15_four_hand_patches() {
    for (name, role) in [
        ("Mirri, Weatherlight Duelist", "evasion"),
        ("Unbreakable Formation", "anthem"),
        ("Beluna Grandsquall // Seek Thrills", "draw"),
        ("Boiling Rock Rioter", "recursion"),
    ] {
        assert_eq!(patch(name, "add"), [role], "{name}");
    }
}

/// The patches that took `lifegain` off these lands are gone, so the rules' answer stands.
#[test]
fn ruling_19_no_patch_takes_the_lifegain_back() {
    for name in ["Radiant Fountain", "Glimmerpost", "Plaza of Harmony"] {
        assert!(patch(name, "remove").is_empty(), "{name}");
    }
}

#[test]
fn ruling_16_lasting_exile_replacements_are_graveyard_hate() {
    check(&[
        ("Kalitas, Traitor of Ghet", "gy-hate", ""),
        ("Anafenza, the Foremost", "gy-hate", ""),
        ("Samurai of the Pale Curtain", "gy-hate", ""),
        ("Valgavoth, Terror Eater", "gy-hate", ""),
        ("Void Maw", "gy-hate", ""),
        ("Rayami, First of the Fallen", "gy-hate", ""),
        ("Draugr Necromancer", "gy-hate", ""),
        ("Rod of Absorption", "gy-hate", ""),
        ("River Song's Diary", "gy-hate", ""),
        ("Brittle Blast", "gy-hate", ""),
        ("Anger of the Gods", "", "gy-hate"),
        ("Frostwielder", "", "gy-hate"),
        ("Torch the Tower", "", "gy-hate"),
        ("Darigaaz Reincarnated", "", "gy-hate"),
        ("Ugin's Nexus", "", "gy-hate"),
        ("Abandoned Sarcophagus", "", "gy-hate"),
        ("Lorcan, Warlock Collector", "", "gy-hate"),
        ("Gandalf of the Secret Fire", "", "gy-hate"),
        ("Feather, the Redeemed", "", "gy-hate"),
        ("Arcane Heist", "", "gy-hate"),
        ("Eater of the Dead", "gy-hate", ""),
        ("Veteran Survivor", "gy-hate", ""),
    ]);
}

#[test]
fn ruling_17_an_entry_replacement_is_stax_not_removal() {
    check(&[
        ("Containment Priest", "stax", "removal"),
        ("Hallowed Moonlight", "", "removal stax"),
        ("Mistcaller", "", "removal stax"),
    ]);
}

#[test]
fn ruling_18_a_repeatable_one_turn_freeze_is_stax() {
    check(&[
        ("Frost Titan", "stax removal", ""),
        ("Barl's Cage", "stax", ""),
        ("Wall of Frost", "stax", ""),
        ("Kefnet's Monument", "stax", ""),
        ("Tamiyo, the Moon Sage", "stax", ""),
        ("Shisato, Whispering Hunter", "stax", ""),
        ("Mesmerizing Benthid", "stax", ""),
        ("Dreamshackle Geist", "stax", ""),
        ("Lorthos, the Tidemaker", "stax", ""),
        ("Joven's Ferrets", "stax", ""),
        ("Archipelagore", "stax", ""),
        ("Vorinclex, Voice of Hunger", "stax", ""),
        ("Frost Breath", "", "stax"),
        ("Abominable Treefolk", "", "stax"),
        ("Chillbringer", "", "stax"),
        ("Yosei, the Morning Star", "", "stax"),
        ("Sleeper Dart", "", "stax"),
        ("Saiba Trespassers", "", "stax"),
        ("Apes of Rath", "", "stax"),
        ("Cinder Marsh", "", "stax"),
        ("Stitcher's Graft", "", "stax"),
        ("Samite Alchemist", "", "stax"),
    ]);
}

#[test]
fn ruling_19_a_land_that_gains_two_or_more_life_is_lifegain() {
    check(&[
        ("Radiant Fountain", "lifegain", ""),
        ("Glimmerpost", "lifegain", ""),
        ("Plaza of Harmony", "lifegain", ""),
        ("Scoured Barrens", "", "lifegain"),
    ]);
}

#[test]
fn ruling_20_a_card_returning_only_itself_to_the_library_is_not_recursion() {
    check(&[
        ("Gate Colossus", "", "recursion"),
        ("Bookwurm", "", "recursion"),
        ("Moss-Pit Skeleton", "", "recursion"),
        ("Guan Yu, Sainted Warrior", "", "recursion"),
        ("Screaming Swarm", "", "recursion"),
        ("Enigma Sphinx", "", "recursion"),
        ("Champion of Stray Souls", "reanimate", "recursion"),
        ("Academy Ruins", "recursion", ""),
        ("Daniels, Temporal Agent", "recursion", ""),
        ("Seasons Past", "recursion", ""),
        ("Cathartic Parting", "recursion", ""),
        ("Zask, Skittering Swarmlord", "recursion", ""),
    ]);
}
