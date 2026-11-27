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
pub mod splice;
pub mod style;

pub use buffer::{Buffer, BufferId, is_batch, text_from_utf8};
pub use fragments::Missing;
pub use selection::{Selection, Span};
pub use splice::{Author, Gravity, Splice, phi};
pub use style::Indent;
