use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use grep_matcher::Matcher;
use grep_regex::RegexMatcher;
use grep_searcher::sinks::Lossy;
use grep_searcher::{BinaryDetection, SearcherBuilder};

use super::folder;
use super::walk::{Filter, entries};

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
) -> anyhow::Result<Vec<Hit>> {
    let mut hits = Vec::new();

    grep_each(dir, pattern, filter, skip_binary, cancelled, |hit| hits.push(hit))?;

    Ok(hits)
}

pub fn grep_each(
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

    for entry in entries(dir, filter) {
        if cancelled.load(Ordering::Relaxed) {
            break;
        }

        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }

        let path = entry.path();
        let relative = path.strip_prefix(dir).expect("the walk stays under dir");
        let relative = relative.to_string_lossy();
        let _ = searcher.search_path(
            &matcher,
            path,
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
    }

    Ok(())
}
