/// One line of the execution log.
#[derive(Debug, Clone)]
pub enum Event {
    /// An instruction executed cleanly.
    Step {
        at: usize,
        label: String,
        note: String,
    },
    /// The engine would park on this instruction until a later frame.
    Yield {
        at: usize,
        label: String,
        note: String,
    },
    /// The program did something the simulation cannot decide.
    Nondeterministic {
        at: usize,
        label: String,
        note: String,
    },
    /// The interpreter hit a word it does not know; the engine skips 4 bytes.
    Unknown { at: usize, op: u32 },
}

impl Event {
    pub fn kind(&self) -> &'static str {
        match self {
            Event::Step { .. } => "step",
            Event::Yield { .. } => "yield",
            Event::Nondeterministic { .. } => "random",
            Event::Unknown { .. } => "unknown",
        }
    }

    pub fn at(&self) -> usize {
        match self {
            Event::Step { at, .. }
            | Event::Yield { at, .. }
            | Event::Nondeterministic { at, .. }
            | Event::Unknown { at, .. } => *at,
        }
    }

    pub fn label(&self) -> String {
        match self {
            Event::Step { label, .. }
            | Event::Yield { label, .. }
            | Event::Nondeterministic { label, .. } => label.clone(),
            Event::Unknown { op, .. } => format!("op_{op:04x}"),
        }
    }

    pub fn note(&self) -> String {
        match self {
            Event::Step { note, .. }
            | Event::Yield { note, .. }
            | Event::Nondeterministic { note, .. } => note.clone(),
            Event::Unknown { .. } => String::new(),
        }
    }
}
