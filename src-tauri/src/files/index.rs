//! A compact in-memory filename index: `(id, parent id, name, flags)` per
//! entry, with paths rebuilt by walking parents.
//!
//! The same structure holds an NTFS volume (ids are MFT record numbers) and
//! the folder-walk fallback (ids are handed out in order).

use std::collections::HashMap;

/// Parent of a root entry. A root's name is its full path (`C:`,
/// `C:\Users\me\Desktop`).
pub const NO_PARENT: u64 = u64::MAX;

pub const DIR: u16 = 1;
pub const HIDDEN: u16 = 2;
pub const SYSTEM: u16 = 4;

/// Deepest parent chain followed; anything longer is a broken loop.
const MAX_DEPTH: usize = 128;

/// One file or folder as it travels between reader, wire and index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub id: u64,
    pub parent: u64,
    pub flags: u16,
    pub name: String,
}

#[derive(Debug, Clone, Copy)]
pub struct Entry {
    pub id: u64,
    pub parent: u64,
    pub flags: u16,
    name_len: u16,
    name_off: u32,
    /// Which characters the name contains, to reject most entries cheaply.
    pub mask: u64,
}

#[derive(Default)]
pub struct Index {
    entries: Vec<Entry>,
    names: String,
    slots: HashMap<u64, u32>,
    /// Bytes of `names` no entry points at any more.
    garbage: usize,
}

/// Bit per letter and digit, one for each common separator, one for the rest.
pub fn char_mask(s: &str) -> u64 {
    s.chars().fold(0, |m, c| {
        let bit = match c.to_ascii_lowercase() {
            c @ 'a'..='z' => c as u32 - 'a' as u32,
            c @ '0'..='9' => 26 + c as u32 - '0' as u32,
            '.' => 36,
            '_' => 37,
            '-' => 38,
            ' ' => 39,
            _ => 40,
        };
        m | 1 << bit
    })
}

impl Index {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn name(&self, e: &Entry) -> &str {
        let start = e.name_off as usize;
        &self.names[start..start + e.name_len as usize]
    }

    pub fn get(&self, id: u64) -> Option<&Entry> {
        self.slots.get(&id).map(|&i| &self.entries[i as usize])
    }

    /// Inserts, or renames / moves an existing id.
    pub fn upsert(&mut self, r: &Record) {
        // NTFS names are at most 255 UTF-16 units; anything bigger is junk.
        let (Ok(name_len), Ok(name_off)) =
            (u16::try_from(r.name.len()), u32::try_from(self.names.len()))
        else {
            return;
        };
        let slot = self.slots.get(&r.id).copied();
        if let Some(i) = slot {
            let old = self.entries[i as usize];
            if self.name(&old) == r.name {
                let e = &mut self.entries[i as usize];
                e.parent = r.parent;
                e.flags = r.flags;
                return;
            }
            self.garbage += old.name_len as usize;
        }
        self.names.push_str(&r.name);
        let entry = Entry {
            id: r.id,
            parent: r.parent,
            flags: r.flags,
            name_len,
            name_off,
            mask: char_mask(&r.name),
        };
        match slot {
            Some(i) => self.entries[i as usize] = entry,
            None => {
                self.slots.insert(r.id, self.entries.len() as u32);
                self.entries.push(entry);
            }
        }
        self.compact_if_wasteful();
    }

    pub fn remove(&mut self, id: u64) {
        let Some(i) = self.slots.remove(&id) else {
            return;
        };
        let gone = self.entries.swap_remove(i as usize);
        self.garbage += gone.name_len as usize;
        if let Some(moved) = self.entries.get(i as usize) {
            self.slots.insert(moved.id, i);
        }
        self.compact_if_wasteful();
    }

    fn compact_if_wasteful(&mut self) {
        if self.garbage < 1 << 20 || self.garbage < self.names.len() / 2 {
            return;
        }
        let mut names = String::with_capacity(self.names.len() - self.garbage);
        for e in &mut self.entries {
            let start = e.name_off as usize;
            e.name_off = names.len() as u32;
            names.push_str(&self.names[start..start + e.name_len as usize]);
        }
        self.names = names;
        self.garbage = 0;
    }

    #[cfg(test)]
    pub fn record(&self, e: &Entry) -> Record {
        Record {
            id: e.id,
            parent: e.parent,
            flags: e.flags,
            name: self.name(e).to_string(),
        }
    }

    /// Full path of `id`, or `None` if a parent is unknown.
    pub fn path(&self, id: u64) -> Option<String> {
        let mut parts = Vec::new();
        let mut at = id;
        loop {
            if parts.len() > MAX_DEPTH {
                return None;
            }
            let e = self.get(at)?;
            parts.push(self.name(e));
            if e.parent == NO_PARENT {
                break;
            }
            at = e.parent;
        }
        parts.reverse();
        let path = parts.join("\\");
        // A bare drive needs its separator to mean the root folder.
        Some(if path.ends_with(':') {
            path + "\\"
        } else {
            path
        })
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn rec(id: u64, parent: u64, name: &str, flags: u16) -> Record {
        Record {
            id,
            parent,
            flags,
            name: name.into(),
        }
    }

    /// `C:\Users\me\kit\README.md` plus a few neighbours.
    pub fn sample() -> Index {
        let mut ix = Index::default();
        for r in [
            rec(5, NO_PARENT, "C:", DIR),
            rec(10, 5, "Users", DIR),
            rec(11, 10, "me", DIR),
            rec(12, 11, "kit", DIR),
            rec(13, 12, "README.md", 0),
            rec(14, 11, "Q3 deck.pptx", 0),
        ] {
            ix.upsert(&r);
        }
        ix
    }

    #[test]
    fn rebuilds_paths_in_any_insert_order() {
        let mut ix = Index::default();
        ix.upsert(&rec(13, 12, "README.md", 0));
        assert_eq!(ix.path(13), None, "parent not seen yet");
        ix.upsert(&rec(12, 5, "kit", DIR));
        ix.upsert(&rec(5, NO_PARENT, "C:", DIR));
        assert_eq!(ix.path(13).as_deref(), Some("C:\\kit\\README.md"));
        assert_eq!(ix.path(5).as_deref(), Some("C:\\"));
    }

    #[test]
    fn moving_a_folder_moves_its_children() {
        let mut ix = sample();
        ix.upsert(&rec(12, 10, "kit-old", DIR));
        assert_eq!(
            ix.path(13).as_deref(),
            Some("C:\\Users\\kit-old\\README.md")
        );
        assert_eq!(ix.len(), 6);
    }

    #[test]
    fn removing_keeps_other_lookups_right() {
        let mut ix = sample();
        ix.remove(10);
        ix.remove(999);
        assert_eq!(ix.len(), 5);
        assert!(ix.get(10).is_none());
        assert_eq!(ix.path(14), None, "orphaned");
        assert_eq!(ix.name(ix.get(14).unwrap()), "Q3 deck.pptx");
    }

    #[test]
    fn parent_loops_do_not_hang() {
        let mut ix = Index::default();
        ix.upsert(&rec(1, 2, "a", DIR));
        ix.upsert(&rec(2, 1, "b", DIR));
        assert_eq!(ix.path(1), None);
    }
}
