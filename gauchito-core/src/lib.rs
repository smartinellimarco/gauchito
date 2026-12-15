mod seq;
mod stab;
mod vector;
mod wire;

mod fragments;
mod names;
pub mod splice;

pub mod buffer;
mod log;
mod ops;
mod undo;

pub mod marks;
pub mod selection;

pub mod diff;
pub mod grapheme;
pub mod lines;
pub mod search;
pub mod style;

pub mod disk;
pub mod fuzzy;
pub mod paths;

pub use buffer::{Buffer, BufferId, Refused, is_batch, text_from_utf8};
pub use selection::{Range, Selection};
pub use splice::{Edit, Gravity, Splice};
pub use style::Indent;

#[cfg(test)]
#[path = "tests/perf.rs"]
mod perf;

#[cfg(test)]
#[path = "tests/replicas.rs"]
mod replicas;
