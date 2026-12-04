pub mod buffer;
pub mod diff;
pub mod disk;
mod fragments;
pub mod fuzzy;
pub mod grapheme;
pub mod marks;
pub mod movement;
pub mod paths;
pub mod search;
pub mod selection;
mod seq;
pub mod splice;
mod stab;
pub mod style;

pub use buffer::{Buffer, BufferId, is_batch, text_from_utf8};
pub use fragments::Missing;
pub use selection::{Selection, Span};
pub use splice::{Author, Edit, Gravity, Splice};
pub use style::Indent;

#[cfg(test)]
#[path = "tests/perf.rs"]
mod perf;
