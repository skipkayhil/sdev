use std::{cmp::Reverse, path::is_separator};

use frizbee::{Config, MatchIndices, Matcher, Matching, Pattern};

/// Prefer matches in the final path component without filtering out full-path hits.
pub fn rank_paths(paths: &[String], query: &[Pattern], matches: &mut Vec<MatchIndices>) {
    if query.is_empty() {
        return;
    }

    // Only unqualified positive terms contribute to the basename preference.
    let positive: Vec<_> = query
        .iter()
        .filter(|pattern| !pattern.negated)
        .cloned()
        .collect();
    let mut basenames = (!positive.is_empty()
        && positive.iter().all(|pattern| {
            !pattern.needle.chars().any(is_separator)
                && matches!(pattern.config.matching, None | Some(Matching::Substring))
        }))
    .then(|| Matcher::from_patterns(&positive, &Config::default()));

    let mut ranked: Vec<_> = matches
        .drain(..)
        .map(|mut hit| {
            let path = paths[hit.index as usize].as_str();
            let basename_rank = basenames.as_mut().and_then(|matcher| {
                let basename = path.rsplit(is_separator).next().unwrap();
                let basename_hit = matcher.match_one_indices(basename, hit.index)?;

                // Replace the full path's match with just the basename's
                let start = (path.len() - basename.len()) as u32;
                hit.indices = basename_hit.indices;
                for index in &mut hit.indices {
                    *index += start;
                }
                Some((basename_hit.exact, basename_hit.score))
            });

            let key = (
                Reverse(basename_rank),
                Reverse(hit.score),
                path.chars().count(),
                path,
            );
            (key, hit)
        })
        .collect();
    ranked.sort_unstable_by_key(|(key, _)| *key);
    matches.extend(ranked.into_iter().map(|(_, hit)| hit));
}
