//! The rules (Python's `engine.py`), one file per section of the Python:
//!
//! | file | engine.py section |
//! |---|---|
//! | values.rs | helpers, values / threat |
//! | life.rs | lose_life ... eliminate |
//! | mana.rs | mana, costs |
//! | zones.rs | zones: draw, tokens, enter, leave, die, lands |
//! | cast.rs | casting, on_cast, resolve |
//! | stack.rs | triggered abilities, the stack, priority, counterspells |
//! | removal.rs | removal, wipes |
//! | tutors.rs | tutors and the Game Changer mechanics |
//! | hooks.rs | calling card code (cardimpl.py's dispatch) |
//! | combat.rs | ais.py: combat |
//! | turn.rs | ais.py: lands, upkeep, end step, the turn, mulligans, a game |

pub mod activation;
pub mod altcost;
pub mod cast;
pub mod chars;
pub mod choice;
pub mod combat;
pub mod control;
pub mod cost;
pub mod damage;
pub mod dungeon;
pub mod exile;
pub mod gycast; // --- gycast (2026-12-13): casting from a graveyard by permission, flashback and escape prices
pub mod hooks;
pub mod hybrid;
pub mod life;
pub mod mana;
pub mod mana_search;
pub mod pool;
pub mod removal;
pub mod repl;
mod required;
pub mod reserve;
pub mod shock;
pub mod stack;
pub mod turn;
pub mod tutors;
pub mod values;
pub mod ward;
pub mod zones;

/// A play-by-play line, when the game is traced (`--trace`). The arguments are only formatted then.
#[macro_export]
macro_rules! glog {
    ($g:expr, $($arg:tt)*) => {
        if $g.log.is_some() || $g.link.sink.is_some() {
            let line = format!("R{:<2} {}", $g.round, format!($($arg)*));
            if let Some(sink) = $g.link.sink.clone() {
                sink.line(&$g, &line, None);
            }
            if let Some(log) = $g.log.as_mut() {
                log.push(line);
            }
        }
    };
}
