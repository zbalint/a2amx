//! Prefix-key state machine for the attach client.
//!
//! Human input passes through untouched except for the configurable prefix
//! (default Ctrl-B, byte 0x02). Prefix twice sends a literal prefix. The
//! machine tolerates reads split at any byte and never interprets bytes inside
//! a bracketed paste (`ESC[200~` ... `ESC[201~`).

use anyhow::{Result, bail};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Detach,
    SessionPicker,
    ScrollMode,
    Release,
    StatusLine,
    ViewerMode,
    TeamMember(u8),
    TeamNext,
    TeamPrev,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Bytes to send to the hosted session unchanged.
    Forward(Vec<u8>),
    Command(Command),
}

const PASTE_START: &[u8] = b"\x1b[200~";
const PASTE_END: &[u8] = b"\x1b[201~";

/// Parse the restricted control-byte notation accepted by the attach client.
pub fn parse_prefix(spec: &str) -> Result<u8> {
    let normalized = spec.to_ascii_lowercase();
    if normalized == "c-space" {
        return Ok(0);
    }

    let Some(key) = normalized.strip_prefix("c-") else {
        bail!(
            "invalid prefix {spec:?}: expected C-space, C-a through C-z, C-\\\\, C-], C-^, or C-_"
        );
    };

    if key == "[" {
        bail!("invalid prefix {spec:?}: C-[ is ESC, which is reserved and not accepted");
    }

    if let &[byte @ b'a'..=b'z'] = key.as_bytes() {
        if let Some(reason) = reserved_letter(byte) {
            bail!(
                "invalid prefix {spec:?}: C-{key} is {reason}, which is reserved and not accepted"
            );
        }
        return Ok(byte & 0x1f);
    }

    if let &[byte @ (b'\\' | b']' | b'^' | b'_')] = key.as_bytes() {
        return Ok(byte & 0x1f);
    }

    if matches!(key, "@" | "?") {
        bail!("invalid prefix {spec:?}: C-{key} is not in the accepted control-byte range");
    }

    bail!(
        "invalid prefix {spec:?}: unsupported key; accepted controls are C-space, C-a..C-z, C-\\\\, C-], C-^, and C-_"
    );
}

fn reserved_letter(byte: u8) -> Option<&'static str> {
    match byte {
        b'i' => Some("Tab"),
        b'j' => Some("LF"),
        b'm' => Some("CR"),
        _ => None,
    }
}

/// Format a prefix byte using the canonical control-key notation.
pub fn format_prefix(byte: u8) -> String {
    match byte {
        0 => "C-space".to_owned(),
        1..=8 | 11..=12 | 14..=26 => format!("C-{}", (b'a' + byte - 1) as char),
        0x1c => "C-\\".to_owned(),
        0x1d => "C-]".to_owned(),
        0x1e => "C-^".to_owned(),
        0x1f => "C-_".to_owned(),
        _ => format!("0x{byte:02x}"),
    }
}

fn command_for(byte: u8) -> Option<Command> {
    match byte {
        b'd' => Some(Command::Detach),
        b'w' => Some(Command::SessionPicker),
        b'[' => Some(Command::ScrollMode),
        b's' => Some(Command::StatusLine),
        b'v' => Some(Command::ViewerMode),
        b'r' => Some(Command::Release),
        b'1'..=b'9' => Some(Command::TeamMember(byte - b'0')),
        b'n' => Some(Command::TeamNext),
        b'p' => Some(Command::TeamPrev),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PasteState {
    Outside { matched: usize },
    Inside { matched: usize },
}

/// What one input byte does: forwarded, consumed with no output, or a command.
enum Step {
    Forward,
    Swallow,
    Command(Command),
}

pub struct PrefixMachine {
    prefix: u8,
    pending_prefix: bool,
    paste: PasteState,
}

impl PrefixMachine {
    pub fn new(prefix: u8) -> Self {
        Self {
            prefix,
            pending_prefix: false,
            paste: PasteState::Outside { matched: 0 },
        }
    }

    /// Consume one read of human input. Adjacent forwarded bytes are coalesced
    /// into a single `Forward`. State carries over to the next call.
    pub fn feed(&mut self, input: &[u8]) -> Vec<Action> {
        self.feed_inner(input, false).1
    }

    /// Consume human input up to and including the first `Action::Command`,
    /// returning the number of bytes consumed and the actions produced.
    pub fn feed_until_command(&mut self, input: &[u8]) -> (usize, Vec<Action>) {
        self.feed_inner(input, true)
    }

    fn feed_inner(&mut self, input: &[u8], stop_on_command: bool) -> (usize, Vec<Action>) {
        let mut actions = Vec::new();
        let mut forwarded = Vec::new();

        for (index, &byte) in input.iter().enumerate() {
            match self.step(byte) {
                Step::Forward => forwarded.push(byte),
                Step::Swallow => {}
                Step::Command(command) => {
                    Self::flush_forward(&mut actions, &mut forwarded);
                    actions.push(Action::Command(command));
                    if stop_on_command {
                        return (index + 1, actions);
                    }
                }
            }
        }

        Self::flush_forward(&mut actions, &mut forwarded);
        (input.len(), actions)
    }

    fn step(&mut self, byte: u8) -> Step {
        if matches!(self.paste, PasteState::Inside { .. }) {
            self.advance_paste_marker(byte, PASTE_END);
            return Step::Forward;
        }
        if self.pending_prefix {
            self.pending_prefix = false;
            if byte == self.prefix {
                self.advance_paste_marker(byte, PASTE_START);
                return Step::Forward;
            }
            return command_for(byte).map_or(Step::Swallow, Step::Command);
        }
        if byte == self.prefix {
            self.pending_prefix = true;
            return Step::Swallow;
        }
        self.advance_paste_marker(byte, PASTE_START);
        Step::Forward
    }

    fn flush_forward(actions: &mut Vec<Action>, forwarded: &mut Vec<u8>) {
        if !forwarded.is_empty() {
            actions.push(Action::Forward(std::mem::take(forwarded)));
        }
    }

    fn advance_paste_marker(&mut self, byte: u8, marker: &[u8]) {
        let matched = match self.paste {
            PasteState::Outside { matched } | PasteState::Inside { matched } => matched,
        };

        let next = if byte == marker[matched] {
            matched + 1
        } else if byte == marker[0] {
            1
        } else {
            0
        };

        if next == marker.len() {
            self.paste = if marker == PASTE_START {
                PasteState::Inside { matched: 0 }
            } else {
                PasteState::Outside { matched: 0 }
            };
        } else {
            self.paste = match self.paste {
                PasteState::Outside { .. } => PasteState::Outside { matched: next },
                PasteState::Inside { .. } => PasteState::Inside { matched: next },
            };
        }
    }
}
