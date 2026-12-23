//! Repairs after the third review of the Vivi list's branch.

use sim_core::state::Game;
use sim_core::tag::Tag;
use sim_core::testkit::*;

fn tags_of(g: &Game, name: &str) -> (Option<String>, Option<String>) {
    let d = g.db.get(card(g, name));
    (d.tags.str(Tag::Rem).map(str::to_string), d.tags.str(Tag::Tgt).map(str::to_string))
}

// ================================================================== 2. Eldrazi Confluence's tags
#[test]
fn a_tag_an_override_writes_is_not_replaced_by_the_one_its_abilities_suggest() {
    let g = table(&["cloud", "yshtola"]);
    assert_eq!(tags_of(&g, "Eldrazi Confluence"), (Some("shrink3".into()), Some("c".into())));
}
