//! JD's role rulings of 2026-12-24, 21 and 22. Every row is a real card with its real Oracle text; rules only.

use cardgen::knowledge::Index;
use cardgen::roles::Classifier;

const ORACLE: &str = r###"{"meta":{"schema":1,"bulk_updated_at":"2026-12-23T10:02:10+00:00"},"cards":[
{"name":"Amber Prison","mana_cost":"{4}","cmc":4.0,"type_line":"Artifact","oracle_text":"You may choose not to untap this artifact during your untap step.\n{4}, {T}: Tap target artifact, creature, or land. That permanent doesn't untap during its controller's untap step for as long as this artifact remains tapped.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"1c69fdcf-ba87-480a-88df-70aa4ec9fff0"},
{"name":"Deserter's Quarters","mana_cost":"{2}","cmc":2.0,"type_line":"Artifact","oracle_text":"You may choose not to untap this artifact during your untap step.\n{6}, {T}: Tap target creature. It doesn't untap during its controller's untap step for as long as this artifact remains tapped.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"aa8e0e77-4bbe-42d3-a3db-034fd114f9d7"},
{"name":"Entrancing Lyre","mana_cost":"{3}","cmc":3.0,"type_line":"Artifact","oracle_text":"You may choose not to untap this artifact during your untap step.\n{X}, {T}: Tap target creature with power X or less. It doesn't untap during its controller's untap step for as long as this artifact remains tapped.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"9f70b907-586f-4c5d-bb7f-8aadf640ada9"},
{"name":"Ice Floe","mana_cost":"","cmc":0.0,"type_line":"Land","oracle_text":"You may choose not to untap this land during your untap step.\n{T}: Tap target creature without flying that's attacking you. It doesn't untap during its controller's untap step for as long as this land remains tapped.","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"cfaaead2-09e8-47cb-9e39-8570b8d8de86"},
{"name":"Mana Leech","mana_cost":"{2}{B}","cmc":3.0,"type_line":"Creature — Leech","oracle_text":"You may choose not to untap this creature during your untap step.\n{T}: Tap target land. It doesn't untap during its controller's untap step for as long as this creature remains tapped.","power":"1","toughness":"1","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"cad05528-917b-4296-9d23-ba9433612709"},
{"name":"Mole Worms","mana_cost":"{2}{B}","cmc":3.0,"type_line":"Creature — Worm","oracle_text":"You may choose not to untap this creature during your untap step.\n{T}: Tap target land. It doesn't untap during its controller's untap step for as long as this creature remains tapped.","power":"1","toughness":"1","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"b86ccfc1-a26b-4942-9d77-fef7676c77be"},
{"name":"Phyrexian Gremlins","mana_cost":"{2}{B}","cmc":3.0,"type_line":"Creature — Phyrexian Gremlin","oracle_text":"You may choose not to untap this creature during your untap step.\n{T}: Tap target artifact. It doesn't untap during its controller's untap step for as long as this creature remains tapped.","power":"1","toughness":"1","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"407a0761-7ccc-4607-8df6-e744d30a81a0"},
{"name":"Rust Tick","mana_cost":"{3}","cmc":3.0,"type_line":"Artifact Creature — Insect","oracle_text":"You may choose not to untap this creature during your untap step.\n{1}, {T}: Tap target artifact. It doesn't untap during its controller's untap step for as long as this creature remains tapped.","power":"1","toughness":"3","colors":[],"color_identity":[],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"c7f20899-2625-4b3a-8bd8-0bcee07ed86e"},
{"name":"Sand Squid","mana_cost":"{3}{U}","cmc":4.0,"type_line":"Creature — Squid Beast","oracle_text":"Islandwalk (This creature can't be blocked as long as defending player controls an Island.)\nYou may choose not to untap this creature during your untap step.\n{T}: Tap target creature. That creature doesn't untap during its controller's untap step for as long as this creature remains tapped.","power":"2","toughness":"2","colors":["U"],"color_identity":["U"],"keywords":["Landwalk","Islandwalk"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"40578245-2cb8-4a6a-aeff-2252719c2d1c"},
{"name":"Somnophore","mana_cost":"{2}{U}{U}","cmc":4.0,"type_line":"Creature — Illusion","oracle_text":"Flying\nWhenever this creature deals damage to a player, tap target creature that player controls. That creature doesn't untap during its controller's untap step for as long as this creature remains on the battlefield.","power":"2","toughness":"2","colors":["U"],"color_identity":["U"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"86541bba-7db8-4893-addf-8a4a42168ce4"},
{"name":"Thalakos Dreamsower","mana_cost":"{2}{U}","cmc":3.0,"type_line":"Creature — Thalakos Wizard","oracle_text":"Shadow (This creature can block or be blocked by only creatures with shadow.)\nYou may choose not to untap this creature during your untap step.\nWhenever this creature deals damage to an opponent, tap target creature. That creature doesn't untap during its controller's untap step for as long as this creature remains tapped.","power":"1","toughness":"1","colors":["U"],"color_identity":["U"],"keywords":["Shadow"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"5f71c09a-47fb-4bb2-9329-78f5bb195e5d"},
{"name":"Whip Vine","mana_cost":"{2}{G}","cmc":3.0,"type_line":"Creature — Plant Wall","oracle_text":"Defender; reach (This creature can block creatures with flying.)\nYou may choose not to untap this creature during your untap step.\n{T}: Tap target creature with flying blocked by this creature. That creature doesn't untap during its controller's untap step for as long as this creature remains tapped.","power":"1","toughness":"4","colors":["G"],"color_identity":["G"],"keywords":["Reach","Defender"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"4e90ddce-1765-44e4-9b3c-e576f3a1bcd4"},
{"name":"Neko-Te","mana_cost":"{3}","cmc":3.0,"type_line":"Artifact — Equipment","oracle_text":"Whenever equipped creature deals damage to a creature, tap that creature. That creature doesn't untap during its controller's untap step for as long as this Equipment remains on the battlefield.\nWhenever equipped creature deals damage to a player, that player loses 1 life.\nEquip {2}","colors":[],"color_identity":[],"keywords":["Equip"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"a1d2944e-6668-4157-aac5-54572759c05c"},
{"name":"Dread Wight","mana_cost":"{3}{B}{B}","cmc":5.0,"type_line":"Creature — Zombie","oracle_text":"At end of combat, put a paralyzation counter on each creature blocking or blocked by this creature and tap those creatures. Each of those creatures doesn't untap during its controller's untap step for as long as it has a paralyzation counter on it. Each of those creatures gains \"{4}: Remove a paralyzation counter from this creature.\"","power":"3","toughness":"4","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f9078d79-3250-44e8-aba1-ab52e0ba4425"},
{"name":"Dungeon Geists","mana_cost":"{2}{U}{U}","cmc":4.0,"type_line":"Creature — Spirit","oracle_text":"Flying\nWhen this creature enters, tap target creature an opponent controls. That creature doesn't untap during its controller's untap step for as long as you control this creature.","power":"3","toughness":"3","colors":["U"],"color_identity":["U"],"keywords":["Flying"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"ab5ebae2-cd77-4a7d-a93b-8042cd486429"},
{"name":"Claustrophobia","mana_cost":"{1}{U}{U}","cmc":3.0,"type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nWhen this Aura enters, tap enchanted creature.\nEnchanted creature doesn't untap during its controller's untap step.","colors":["U"],"color_identity":["U"],"keywords":["Enchant"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"62d8c8c8-bc24-42f2-9e2e-9efd08e47bb1"},
{"name":"Garruk, Veiled Butcher","mana_cost":"{3}{B}{B}","cmc":5.0,"type_line":"Legendary Planeswalker — Garruk","oracle_text":"If a creature an opponent controls would die, exile it instead.\n+2: Up to one target creature gets -4/-1 until your next turn.\n−2: Each player sacrifices a creature of their choice. If you sacrificed a creature this way, create a 4/4 green Beast creature token with trample.\n−3: Each opponent discards two cards. For each opponent who didn't discard two nonland cards this way, you draw a card.","loyalty":"5","colors":["B"],"color_identity":["B"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"4a6972fe-348a-4a19-a1d0-bdf8f1f9c792"},
{"name":"Kalitas, Traitor of Ghet","mana_cost":"{2}{B}{B}","cmc":4.0,"type_line":"Legendary Creature — Vampire Warrior","oracle_text":"Lifelink\nIf a nontoken creature an opponent controls would die, instead exile that card and create a 2/2 black Zombie creature token.\n{2}{B}, Sacrifice another Vampire or Zombie: Put two +1/+1 counters on Kalitas.","power":"3","toughness":"4","colors":["B"],"color_identity":["B"],"keywords":["Lifelink"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"e1cfd1cb-44a5-429f-a5c1-e6d29bad1c71"},
{"name":"Valentin, Dean of the Vein // Lisette, Dean of the Root","cmc":1.0,"type_line":"Legendary Creature — Vampire Warlock // Legendary Creature — Human Druid","color_identity":["B","G"],"keywords":["Lifelink","Menace"],"layout":"modal_dfc","legalities":{"commander":"legal"},"oracle_id":"6e1aa07a-5d9b-4daf-8dc4-c1717360855f","card_faces":[{"name":"Valentin, Dean of the Vein","mana_cost":"{B}","type_line":"Legendary Creature — Vampire Warlock","oracle_text":"Menace, lifelink\nIf a nontoken creature an opponent controls would die, exile it instead. When you do, you may pay {2}. If you do, create a 1/1 black and green Pest creature token with \"When this token dies, you gain 1 life.\"","power":"1","toughness":"1","colors":["B"]},{"name":"Lisette, Dean of the Root","mana_cost":"{2}{G}{G}","type_line":"Legendary Creature — Human Druid","oracle_text":"Whenever you gain life, you may pay {1}. If you do, put a +1/+1 counter on each creature you control and those creatures gain trample until end of turn.","power":"4","toughness":"4","colors":["G"]}]},
{"name":"Head of the Hunt","mana_cost":"{2}{B}{B}","cmc":4.0,"type_line":"Creature — Wolf","oracle_text":"Flash\nIf a creature an opponent controls would die, exile it instead. When you do, create a 2/2 green Wolf creature token.","power":"4","toughness":"3","colors":["B"],"color_identity":["B"],"keywords":["Flash"],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"0523e271-5e0b-4e4b-9eac-86f915d18952"},
{"name":"Mesmerizing Benthid","mana_cost":"{3}{U}{U}","cmc":5.0,"type_line":"Creature — Octopus","oracle_text":"When this creature enters, create two 0/2 blue Illusion creature tokens with \"Whenever this token blocks a creature, that creature doesn't untap during its controller's next untap step.\"\nThis creature has hexproof as long as you control an Illusion.","power":"4","toughness":"5","colors":["U"],"color_identity":["U"],"keywords":[],"layout":"normal","legalities":{"commander":"legal"},"oracle_id":"f36d3d87-5596-4c26-b8d0-f2979a166b57"}
]}"###;

fn check(test: &str, rows: &[(&str, &[&str])]) {
    let dir = std::env::temp_dir().join(format!("cardgen-roles-rulings-3-{test}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("oracle.json"), ORACLE).unwrap();
    let index = Index::load(&dir.join("oracle.json")).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let classifier = Classifier::new().unwrap();
    for (name, roles) in rows {
        let card = index.cards.iter().find(|c| c.raw.name.split(" // ").next() == Some(name)).expect(name);
        assert_eq!(classifier.classify(card).unwrap().roles, *roles, "{name}");
    }
}

/// Ruling 21: a repeatable freeze for "as long as" something holds is `stax` as well as `removal`.
#[test]
fn ruling_21_a_repeatable_longer_freeze_is_stax() {
    let both: &[&str] = &["removal", "stax"];
    check(
        "21",
        &[
            ("Amber Prison", both),
            ("Deserter's Quarters", both),
            ("Entrancing Lyre", both),
            ("Ice Floe", both),
            ("Mana Leech", both),
            ("Mole Worms", both),
            ("Phyrexian Gremlins", both),
            ("Rust Tick", both),
            ("Sand Squid", both),
            ("Somnophore", both),
            ("Thalakos Dreamsower", both),
            ("Whip Vine", both),
            ("Neko-Te", &["stax", "drain"]),
            ("Dread Wight", &["stax", "counters"]),
            // Once, on entering, and an Aura on one creature.
            ("Dungeon Geists", &["removal"]),
            ("Claustrophobia", &["removal"]),
        ],
    );
}

/// Ruling 22: past four roles a passive exile line ranks after the active roles; at four or fewer nothing moves.
#[test]
fn ruling_22_a_passive_exile_line_gives_way_at_the_cap() {
    check(
        "22",
        &[
            ("Garruk, Veiled Butcher", &["removal", "tokens", "draw", "discard"]),
            // Printed lifelink is no active role: it is still the one dropped.
            ("Kalitas, Traitor of Ghet", &["sac-outlet", "tokens", "counters", "gy-hate"]),
            ("Valentin, Dean of the Vein", &["tokens", "anthem", "counters", "gy-hate"]),
            ("Head of the Hunt", &["gy-hate", "tokens"]),
        ],
    );
}

/// A freeze that only the created tokens have ranks after the tokens.
#[test]
fn a_freeze_of_the_tokens_follows_the_tokens() {
    check("tokens", &[("Mesmerizing Benthid", &["tokens", "stax"])]);
}
