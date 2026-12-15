pub mod buffer;
pub mod diff;
pub mod disk;
mod fragments;
pub mod fuzzy;
pub mod grapheme;
mod log;
pub mod marks;
pub mod movement;
mod names;
mod ops;
pub mod paths;
pub mod search;
pub mod selection;
mod seq;
pub mod splice;
mod stab;
pub mod style;
mod undo;
mod vector;
mod wire;

pub use buffer::{Buffer, BufferId, Refused, is_batch, text_from_utf8};
pub use selection::{Selection, Span};
pub use splice::{Edit, Gravity, Splice};
pub use style::Indent;

#[cfg(test)]
#[path = "tests/perf.rs"]
mod perf;

#[cfg(test)]
#[path = "tests/replicas.rs"]
mod replicas;
