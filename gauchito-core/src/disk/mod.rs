mod backup;
mod entries;
mod grep;
mod lock;
mod read;
mod save;
mod stamp;
mod walk;
mod watch;

pub use entries::{copy, create_folder, remove, rename};
pub use grep::{Hit, grep};
pub use lock::{locked, locked_all};
pub use read::{locate, read, resolve};
pub use save::{make_folder, save};
pub use stamp::{Stamp, stamp};
pub use walk::{Filter, walk};
pub use watch::{Change, TreeWatcher, Watcher};

#[cfg(test)]
mod tests;
