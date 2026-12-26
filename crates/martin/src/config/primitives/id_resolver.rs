use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use tracing::warn;

/// Resolver for transforming names into unique, non-reserved names
#[derive(Debug, Default, Clone)]
pub struct IdResolver {
    /// name -> unique name
    names: Arc<Mutex<HashMap<String, String>>>,
    /// reserved names
    reserved: HashSet<&'static str>,
}

impl IdResolver {
    /// Creates a new `IdResolver` with the given reserved keywords.
    ///
    /// Assumes that reserved keywords never end in a "dot number" (e.g., "catalog.1")
    #[must_use]
    pub fn new(reserved_keywords: &[&'static str]) -> Self {
        Self {
            names: Arc::new(Mutex::new(HashMap::new())),
            reserved: reserved_keywords.iter().copied().collect(),
        }
    }

    /// Makes sure that every source has a unique, non-reserved name
    ///
    /// Keeps Unicode letters and digits plus `_`, `.` and `-`; runs of any other characters become a single dash.
    /// If an unique source name already exists in the self.names structure ".1", ".2", etc. is appended.
    /// For every name which is changed, a warning is logged.
    ///
    /// ```
    /// let reserved = &["catalog"];
    /// let r = martin::config::primitives::IdResolver::new(reserved);
    ///
    /// // catalog is a reserved name => needs renaming
    /// assert_eq!(r.resolve("catalog", "catalog1".to_string()), "catalog.1");
    /// // same unique_name => same index
    /// assert_eq!(r.resolve("catalog", "catalog1".to_string()), "catalog.1");
    /// // different unique_name => different index
    /// assert_eq!(r.resolve("catalog", "catalog2".to_string()), "catalog.2");
    ///
    /// // disallowed characters are replaced with dashes; non-ASCII letters and digits are kept
    /// assert_eq!(r.resolve("name with disallowed chäractérs 😃", "".to_string()), "name-with-disallowed-chäractérs");
    /// assert_eq!(r.resolve("222_农村居民点_河南省", "".to_string()), "222_农村居民点_河南省");
    /// assert_eq!(r.resolve("name-with_allowed.chars", "".to_string()), "name-with_allowed.chars");
    ///
    /// // not a reserved name => no renaming
    /// assert_eq!(r.resolve("different_name", "different_name1".to_string()), "different_name");
    /// // same unique_name => same index
    /// assert_eq!(r.resolve("different_name", "different_name1".to_string()), "different_name");
    /// // different unique_name => different index
    /// assert_eq!(r.resolve("different_name", "different_name2".to_string()), "different_name.1");
    /// ```
    #[must_use]
    pub fn resolve(&self, name: &str, unique_name: String) -> String {
        let info = if name == unique_name {
            None
        } else {
            Some(unique_name.clone())
        };
        let stanitised_name = Self::sanitise(name);

        let is_reserved_name = self.reserved.contains(stanitised_name.as_str());
        let mut names = self.names.lock().unwrap_or_else(PoisonError::into_inner);
        // simple case if names need not be renamed
        if !is_reserved_name {
            match names.entry(stanitised_name.clone()) {
                Entry::Vacant(e) => {
                    if stanitised_name != name {
                        warn!(
                            source.id.old = %name,
                            source.id.new = %stanitised_name,
                            source.info = %info.as_deref().unwrap_or(""),
                            "Source was renamed: ID may only contain alphanumeric characters or `._-`"
                        );
                    }
                    e.insert(unique_name);
                    return stanitised_name;
                }
                Entry::Occupied(e) => {
                    if e.get() == &unique_name {
                        return stanitised_name;
                    }
                }
            }
        }

        // need to rename => try ".1", ".2", etc. until the value matches
        // assumes that reserved keywords never end in a "dot number" => no special case for this
        let mut index: i32 = 1;
        loop {
            let new_name = format!("{stanitised_name}.{index}");
            index = index
                .checked_add(1)
                .expect("source name collision count should not exceed i32::MAX");
            match names.entry(new_name.clone()) {
                // found new name
                Entry::Vacant(e) => {
                    if is_reserved_name {
                        warn!(
                            source.id.old = %name,
                            source.id.new = %new_name,
                            source.info = %info.as_deref().unwrap_or(""),
                            "Reserved keyword may not be used as a source; renamed"
                        );
                    } else {
                        warn!(
                            source.id.old = %name,
                            source.id.new = %new_name,
                            source.info = %info.as_deref().unwrap_or(""),
                            "Source was renamed: ID must be unique and contain only alphanumeric characters or `._-`"
                        );
                    }
                    e.insert(unique_name);
                    return new_name;
                }
                Entry::Occupied(e) => {
                    if e.get() == &unique_name {
                        // found existing name
                        return new_name;
                    }
                }
            }
        }
    }
    /// replace prohibited characters, except underscores, dashes, and dots with dashes.
    ///
    /// An ID may contain any *Unicode* alphanumeric character — so a source such as
    /// `222_农村居民点_河南省.geojson` keeps its name instead of collapsing into
    /// `222_-----_---` — plus `_`, `.` and `-`. Everything else (whitespace, `/`, `,` which
    /// separates several sources in a request, `%`, control characters, emoji, other
    /// punctuation) becomes `-`.
    ///
    /// Runs of replaced characters collapse into a single `-` and a trailing `-` is trimmed,
    /// so one name never degenerates into a wall of dashes. A name with nothing left (e.g.
    /// only emoji) falls back to `_unnamed_<stable hash>`, which keeps such sources
    /// addressable and distinct from each other.
    fn sanitise(name: &str) -> String {
        let mut out = String::with_capacity(name.len());
        for c in name.chars() {
            if c.is_alphanumeric() || matches!(c, '_' | '.' | '-') {
                out.push(c);
            } else if !out.is_empty() && !out.ends_with('-') {
                out.push('-');
            }
        }
        let out = out.trim_end_matches('-');
        if out.trim_matches(['-', '.']).is_empty() {
            return format!("_unnamed_{:08x}", stable_hash(name));
        }
        out.to_owned()
    }
}

/// Deterministic 32-bit FNV-1a hash, used only to give otherwise unnameable sources a stable ID.
fn stable_hash(value: &str) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in value.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_resolve() {
        let reserved = ["reserved"];
        let r = IdResolver::new(&reserved);

        assert_eq!(r.resolve("a", "a".to_owned()), "a");
        assert_eq!(r.resolve("a", "a".to_owned()), "a");
        assert_eq!(r.resolve("a", "b".to_owned()), "a.1");
        assert_eq!(r.resolve("a", "b".to_owned()), "a.1");
        assert_eq!(r.resolve("b", "a".to_owned()), "b");
        assert_eq!(r.resolve("b", "a".to_owned()), "b");
        // reserved
        assert_eq!(r.resolve("reserved", "a".to_owned()), "reserved.1");
        assert_eq!(r.resolve("reserved", "a".to_owned()), "reserved.1");
        assert_eq!(r.resolve("reserved", "b".to_owned()), "reserved.2");
        // special characters
        assert_eq!(r.resolve("a.1", "a".to_owned()), "a.1.1");
        assert_eq!(r.resolve("a.1", "b".to_owned()), "a.1");
        assert_eq!(r.resolve("a b", "a b".to_owned()), "a-b");
        assert_eq!(r.resolve("a b", "ab2".to_owned()), "a-b.1");
    }

    #[test]
    fn id_resolve_keeps_unicode_names() {
        let r = IdResolver::new(&[]);

        // CJK names survive unchanged, so ids stay readable and distinct
        assert_eq!(
            r.resolve("222_农村居民点_河南省", "1".to_owned()),
            "222_农村居民点_河南省"
        );
        assert_eq!(r.resolve("223_工矿点_全国", "2".to_owned()), "223_工矿点_全国");
        // allowed ASCII punctuation is untouched
        assert_eq!(
            r.resolve("name-with_allowed.chars", "3".to_owned()),
            "name-with_allowed.chars"
        );
        // disallowed characters become a single dash; a trailing dash is trimmed
        assert_eq!(r.resolve("中国 (2024版)", "4".to_owned()), "中国-2024版");
        assert_eq!(r.resolve("a  b", "5".to_owned()), "a-b");
        assert_eq!(r.resolve("a-", "9".to_owned()), "a");
        // `,` separates several sources in one request, so it may never appear in an id
        // (a fresh resolver: `a  b` above already took the id `a-b` on this one)
        assert_eq!(IdResolver::new(&[]).resolve("a,b", "6".to_owned()), "a-b");
        // a name with nothing usable left still gets a stable, unique id
        let emoji = r.resolve("😃😃", "7".to_owned());
        assert!(emoji.starts_with("_unnamed_"), "{emoji}");
        assert_eq!(emoji, IdResolver::new(&[]).resolve("😃😃", "8".to_owned()));
        // whitespace-only and dot-only names used to produce an id that is empty or just `.`,
        // which cannot be addressed; they get the same fallback
        for blank in [" ", "\t", "", "...", ".", "-"] {
            let id = r.resolve(blank, "blank".to_owned());
            assert!(id.starts_with("_unnamed_"), "{blank:?} resolved to {id}");
        }
        // ids stay distinct per name
        assert_ne!(r.resolve("😃", "x".to_owned()), r.resolve("😄", "y".to_owned()));
    }

    #[test]
    fn id_resolve_keeps_unicode_names_unique() {
        let r = IdResolver::new(&["目录"]);

        // two files whose names differ only after sanitising still get distinct ids
        assert_eq!(r.resolve("省份 a", "p1".to_owned()), "省份-a");
        assert_eq!(r.resolve("省份 b", "p2".to_owned()), "省份-b");
        assert_eq!(r.resolve("省份 a", "p3".to_owned()), "省份-a.1");
        // a reserved keyword is still renamed when it is non-ASCII
        assert_eq!(r.resolve("目录", "d".to_owned()), "目录.1");
    }
}
