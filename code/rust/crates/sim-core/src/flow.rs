//! How the engine stops partway through a call. Python does this with exceptions: `OutOfWork` (a runaway game or
//! look-ahead playout used up its step budget) and `TriggerProbe` (while finding out whether a card's hook really
//! triggers, `trigger_window` raises at the hook's commit point). Here every engine function that can be cut short
//! returns `Res<T>`, and `?` carries the stop up to whoever handles it. A plain return value, so a probe (which
//! happens at every converted trigger) costs nothing like an exception or a panic would.

use crate::ids::{PermId, PlayerId};

#[derive(Debug, Clone, PartialEq)]
pub enum Stop {
    /// The game (or a look-ahead playout) used up its engine steps (Python's `E.OutOfWork`).
    OutOfWork,
    /// The session was closed (or rewound) while the engine waited for a person's answer (Python's
    /// `controller.Cancelled`). Unwinds the whole game through `?`.
    Cancelled,
    /// A hook reached its commit point while the engine was only probing whether it triggers (Python's
    /// `TriggerProbe`): who controls the trigger, its source, what it does and how much it matters.
    Probe(Probe),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Probe {
    pub controller: PlayerId,
    pub src: Option<PermId>,
    pub name: String,
    pub imp: f64,
    /// the abilities of a multi-ability hook whose window the probe reached (bit i = ability i, `stack::trigger_ability_window`);
    /// 0 for an ordinary window: the whole hook
    pub abs: u8,
    /// with `abs`: each reached ability's bit, window name and importance, in the order the hook reached them
    pub wins: Vec<(u8, String, f64)>,
    /// the probe stopped at a question to a person (`human::choices::choose`), not at a window: "it triggers"
    pub prompt: bool,
    /// the probe stopped at a `stack::target_window` (the hook chooses targets or modes: `CardImpl::push_choice`)
    pub chooses: bool,
    /// a choose pass's result: what the controller chose as the trigger went on the stack (`stack::choose_on`)
    pub choice: Option<Box<crate::engine::choice::TrigChoice>>,
}

impl Probe {
    /// the probe of an ordinary `trigger_window`
    pub fn at(controller: PlayerId, src: Option<PermId>, name: &str, imp: f64) -> Probe {
        Probe {
            controller,
            src,
            name: name.into(),
            imp,
            abs: 0,
            wins: vec![],
            prompt: false,
            chooses: false,
            choice: None,
        }
    }
}

pub type Res<T = ()> = Result<T, Stop>;
