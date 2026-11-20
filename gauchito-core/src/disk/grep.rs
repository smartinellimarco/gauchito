use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use grep_matcher::Matcher;
use grep_regex::RegexMatcher;
use grep_searcher::sinks::Lossy;
use grep_searcher::{BinaryDetection, SearcherBuilder};

use super::walk::{Filter, entries};

pub struct Hit {
    pub path: String,
    // From 0, like every position.
    pub line: usize,
    pub column: usize,
    pub text: String,
}

// Every line that matches `pattern` in the files `walk` lists. With `skip_binary` a file with a NUL
// byte is skipped, as rg does; a file it can't read is left out. Stops early, with what it found,
// once `cancelled` is set.
pub fn grep(
    dir: &Path,
    pattern: &str,
    filter: Filter,
    skip_binary: bool,
    cancelled: &AtomicBool,
) -> anyhow::Result<Vec<Hit>> {
    let matcher = RegexMatcher::new(pattern)?;
    let binary = if skip_binary { BinaryDetection::quit(b'\x00') } else { BinaryDetection::none() };
    let mut searcher = SearcherBuilder::new().binary_detection(binary).build();
    let mut hits = Vec::new();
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
                hits.push(Hit {
                    path: relative.to_string(),
                    line: number as usize - 1,
                    column,
                    text: line.trim_end_matches(['\n', '\r']).to_string(),
                });
                Ok(!cancelled.load(Ordering::Relaxed))
            }),
        );
    }
    Ok(hits)
}
