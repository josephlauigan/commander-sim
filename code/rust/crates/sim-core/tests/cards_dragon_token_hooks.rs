//! Regression for Lathliss/Utvara Dragon tokens: TokensEnter must reach both damage engines.
use sim_core::{
    engine::zones::{Tokens, make_tokens},
    ids::PlayerId,
    testkit::*,
};
const P: PlayerId = PlayerId(0);

#[test]
fn dragon_token_damage_measurement() {
    for (source, expected) in [("Scourge of Valkas", 4), ("Dragon Tempest", 2)] {
        let mut g = table(&[
            "scion_dragons_retired",
            "miirym-temur-dragons",
            "urza-mono-blue-artifacts",
            "zur-esper-enchantment-control",
        ]);
        perm(&mut g, P, "Lathliss, Dragon Queen");
        perm(&mut g, P, source);
        let before: i32 = g.players.iter().skip(1).map(|p| p.life).sum();
        let tokens = make_tokens(&mut g, P, Tokens { fly: true, types: vec!["dragon"], ..Tokens::new(1, 6) }).unwrap();
        let damage = before - g.players.iter().skip(1).map(|p| p.life).sum::<i32>();
        println!("{source}: one Lathliss/Utvara 6/6 Dragon token dealt {damage} damage");
        assert_eq!(damage, expected);
        if source == "Dragon Tempest" && expected > 0 {
            assert!(!g.perm(tokens[0]).sick);
        }
    }
}
