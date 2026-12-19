use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use grep_matcher::Matcher;
use grep_regex::RegexMatcher;
use grep_searcher::sinks::Lossy;
use grep_searcher::{BinaryDetection, SearcherBuilder};

use super::filter::Filter;
use super::folder;
use super::walk::entries;

pub struct Hit {
    pub path: String,
    pub line: usize,
    pub column: usize,
    pub text: String,
}

pub fn grep(
    dir: &Path,
    pattern: &str,
    filter: Filter,
    skip_binary: bool,
    cancelled: &AtomicBool,
    mut each: impl FnMut(Hit),
) -> anyhow::Result<()> {
    folder(dir)?;

    let matcher = RegexMatcher::new(pattern)?;
    let binary = if skip_binary { BinaryDetection::quit(b'\x00') } else { BinaryDetection::none() };
    let mut searcher = SearcherBuilder::new().binary_detection(binary).build();

    entries(dir, filter, cancelled, &mut |path, kind| {
        if !kind.is_file() {
            return;
        }

        let relative = path.to_string_lossy();
        let _ = searcher.search_path(
            &matcher,
            dir.join(path),
            Lossy(|number, line| {
                let column = matcher.find(line.as_bytes())?.map_or(0, |m| m.start());

                each(Hit {
                    path: relative.to_string(),
                    line: number as usize - 1,
                    column,
                    text: line.trim_end_matches(['\n', '\r']).to_string(),
                });

                Ok(!cancelled.load(Ordering::Relaxed))
            }),
        );
    })
}
