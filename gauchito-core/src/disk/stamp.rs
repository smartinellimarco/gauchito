use std::fmt;
use std::fs;
use std::io;
use std::path::Path;
use std::str::FromStr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    modified: SystemTime,
    len: u64,
}

impl Stamp {
    pub(super) fn of(meta: &fs::Metadata) -> anyhow::Result<Stamp> {
        Ok(Stamp { modified: meta.modified()?, len: meta.len() })
    }
}

impl fmt::Display for Stamp {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.modified.duration_since(UNIX_EPOCH) {
            Ok(after) => write!(f, "{}:{}", after.as_nanos(), self.len),
            Err(before) => write!(f, "-{}:{}", before.duration().as_nanos(), self.len),
        }
    }
}

pub struct NotAStamp;

impl FromStr for Stamp {
    type Err = NotAStamp;

    fn from_str(text: &str) -> Result<Stamp, NotAStamp> {
        let (modified, len) = text.split_once(':').ok_or(NotAStamp)?;
        let len = len.parse().map_err(|_| NotAStamp)?;
        let modified = match modified.strip_prefix('-') {
            Some(before) => UNIX_EPOCH.checked_sub(span(before)?),
            None => UNIX_EPOCH.checked_add(span(modified)?),
        };

        Ok(Stamp { modified: modified.ok_or(NotAStamp)?, len })
    }
}

fn span(nanos: &str) -> Result<Duration, NotAStamp> {
    let nanos: u128 = nanos.parse().map_err(|_| NotAStamp)?;
    let secs = u64::try_from(nanos / 1_000_000_000).map_err(|_| NotAStamp)?;

    Ok(Duration::new(secs, (nanos % 1_000_000_000) as u32))
}

pub fn stamp(path: &Path) -> anyhow::Result<Option<Stamp>> {
    match fs::metadata(path) {
        Ok(meta) => Ok(Some(Stamp::of(&meta)?)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
#[path = "tests/stamp.rs"]
mod tests;
