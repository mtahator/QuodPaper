//! What is kept in memory of the papers read last: up to a number of bytes, not of papers, so
//! many short papers stay and a book does not push the memory up.

use std::collections::VecDeque;

use ep_document_contract::{CitationMarker, PageText, ReferenceFix, TextSpan};
use parking_lot::Mutex;

/// Bytes of page text kept (about 600 full pages).
pub(crate) const TEXT_LIMIT: usize = 64 << 20;
/// Bytes of paper-wide analyses kept; most of it is the page text above, which they share.
pub(crate) const ANALYSIS_LIMIT: usize = 64 << 20;

/// Values by key, the one used last first. The oldest go when all together weigh more than the
/// limit; the newest always stays (it is in use).
pub(crate) struct Kept<K, V> {
    all: VecDeque<(K, V, usize)>,
    bytes: usize,
    limit: usize,
}

impl<K: PartialEq, V: Clone> Kept<K, V> {
    pub(crate) fn new(limit: usize) -> Self {
        Self {
            all: VecDeque::new(),
            bytes: 0,
            limit,
        }
    }

    /// The value of a key, which is then the last to go.
    pub(crate) fn get(&mut self, key: &K) -> Option<V> {
        let at = self.all.iter().position(|(k, ..)| k == key)?;
        let entry = self.all.remove(at)?;
        let value = entry.1.clone();
        self.all.push_front(entry);
        Some(value)
    }

    /// Keep a value of `bytes` in the place of what the key had.
    pub(crate) fn put(&mut self, key: K, value: V, bytes: usize) {
        self.retain(|k| *k != key);
        self.bytes += bytes;
        self.all.push_front((key, value, bytes));
        while self.bytes > self.limit
            && self.all.len() > 1
            && let Some((_, _, gone)) = self.all.pop_back()
        {
            self.bytes -= gone;
        }
    }

    /// Forget the keys `keep` turns down.
    pub(crate) fn retain(&mut self, mut keep: impl FnMut(&K) -> bool) {
        let bytes = &mut self.bytes;
        self.all.retain(|(k, _, b)| {
            let stays = keep(k);
            if !stays {
                *bytes -= b;
            }
            stays
        });
    }

    /// Bytes kept now.
    pub(crate) fn bytes(&self) -> usize {
        self.bytes
    }
}

/// About how much memory a page's text takes.
pub(crate) fn weight(t: &PageText) -> usize {
    std::mem::size_of::<PageText>()
        + t.text.len()
        + std::mem::size_of_val(t.boxes.as_slice())
        + (t.words.len() + t.lines.len()) * std::mem::size_of::<TextSpan>()
}

/// The citation markers of one page as the rules find them, before the corrections of links, with
/// the reference fields they were found with. The lock is held while they are looked for, so two
/// askers share one search.
#[derive(Default)]
pub(crate) struct PageMarkers(pub(crate) Mutex<Option<(Vec<ReferenceFix>, Vec<CitationMarker>)>>);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_oldest_go_first_and_the_newest_always_stays() {
        let mut k: Kept<u32, &str> = Kept::new(10);
        k.put(1, "one", 4);
        k.put(2, "two", 4);
        assert_eq!(k.get(&1), Some("one"));
        k.put(3, "three", 4);
        assert_eq!((k.get(&2), k.bytes()), (None, 8), "1 was used after 2");
        k.put(1, "again", 1);
        assert_eq!((k.get(&1), k.bytes()), (Some("again"), 5));
        k.put(4, "a book", 100);
        assert_eq!(
            (k.get(&4), k.get(&1), k.bytes()),
            (Some("a book"), None, 100)
        );
        k.retain(|_| false);
        assert_eq!(k.bytes(), 0);
    }
}
