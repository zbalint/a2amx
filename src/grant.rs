//! Named opt-in capabilities for confinement.

mod accepted;
mod consent;
mod help;
mod lookup;
mod table;

pub use accepted::{Accepted, parse_accepted, render_accepted};
pub use consent::{consent_lines, consent_question, consent_refusal, escape_notice};
pub use help::{denial_help, render_list};
pub use lookup::{lookup, validate};
pub use table::{Grant, all};
