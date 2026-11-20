use std::fs;
use std::io;
use std::path::Path;
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    modified: SystemTime,
    len: u64,
}
impl Stamp {
    pub(super) fn of(meta: &fs::Metadata) -> anyhow::Result<Stamp> {
        Ok(Stamp {
            modified: meta.modified()?,
            len: meta.len(),
        })
    }
}

pub fn stamp(path: &Path) -> anyhow::Result<Option<Stamp>> {
    match fs::metadata(path) {
        Ok(meta) => Ok(Some(Stamp::of(&meta)?)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
