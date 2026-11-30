//! Compact copy of the same rules used by the psl crate on other platforms.
use flate2::read::GzDecoder;
use std::{io::Read, sync::OnceLock};

const SNAPSHOT: &[u8] = include_bytes!("../../../../assets/public-suffix/rules-2.1.249.txt.gz");

struct Rules {
    bytes: Vec<u8>,
    offsets: Vec<usize>,
}

impl Rules {
    fn load() -> Self {
        let mut bytes = Vec::new();
        GzDecoder::new(SNAPSHOT)
            .read_to_end(&mut bytes)
            .expect("embedded public suffix table is valid gzip");
        let offsets = std::iter::once(0)
            .chain(
                bytes
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &byte)| (byte == b'\n').then_some(i + 1)),
            )
            .collect();
        Self { bytes, offsets }
    }

    fn contains(&self, prefix: &str, domain: &str) -> bool {
        let key = prefix.bytes().chain(domain.bytes());
        let mut start = 0;
        let mut end = self.offsets.len() - 1;
        while start < end {
            let mid = start + (end - start) / 2;
            let line = &self.bytes[self.offsets[mid]..self.offsets[mid + 1] - 1];
            match line.iter().copied().cmp(key.clone()) {
                std::cmp::Ordering::Less => start = mid + 1,
                std::cmp::Ordering::Equal => return true,
                std::cmp::Ordering::Greater => end = mid,
            }
        }
        false
    }
}

pub(super) fn domain_str(host: &str) -> Option<&str> {
    static RULES: OnceLock<Rules> = OnceLock::new();
    let name = host.strip_suffix('.').unwrap_or(host);
    let mut suffix_start = name.rfind('.')? + 1;
    let rules = RULES.get_or_init(Rules::load);
    for start in std::iter::once(0).chain(name.match_indices('.').map(|(i, _)| i + 1)) {
        let candidate = &name[start..];
        let parent = candidate.split_once('.');
        // An exception wins over a wildcard, with its leftmost label removed.
        if let Some((label, _)) = parent
            && rules.contains("!", candidate)
        {
            suffix_start = start + label.len() + 1;
            break;
        }

        // Keep the longest matching rule. A wildcard consumes one label.
        if start < suffix_start
            && (rules.contains("", candidate)
                || parent.is_some_and(|(_, parent)| {
                    rules.contains("*.", parent) && !rules.contains("+", candidate)
                }))
        {
            suffix_start = start;
        }
    }

    // The public suffix needs a label on its left to form a registrable domain.
    let left = name.get(..suffix_start.checked_sub(1)?)?;
    if left.is_empty() {
        return None;
    }
    let domain_start = left.rfind('.').map_or(0, |i| i + 1);
    Some(&name[domain_start..])
}
