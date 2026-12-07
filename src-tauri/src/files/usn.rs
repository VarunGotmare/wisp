//! Parsing `USN_RECORD_V2`, the record both `FSCTL_ENUM_USN_DATA` and the
//! change journal return, and turning journal reasons into index changes.

use super::index::{Index, Record, DIR, HIDDEN, SYSTEM};

/// MFT record number of the volume's root folder.
pub const ROOT_ID: u64 = 5;

pub const REASON_FILE_CREATE: u32 = 0x0000_0100;
pub const REASON_FILE_DELETE: u32 = 0x0000_0200;
pub const REASON_RENAME_OLD_NAME: u32 = 0x0000_1000;
pub const REASON_RENAME_NEW_NAME: u32 = 0x0000_2000;
const REASON_BASIC_INFO_CHANGE: u32 = 0x0000_8000;
/// Journal reasons the tail asks for: the ones that change names or places.
pub const REASON_MASK: u32 = REASON_FILE_CREATE
    | REASON_FILE_DELETE
    | REASON_RENAME_OLD_NAME
    | REASON_RENAME_NEW_NAME
    | REASON_BASIC_INFO_CHANGE;

const ATTR_HIDDEN: u32 = 0x02;
const ATTR_SYSTEM: u32 = 0x04;
const ATTR_DIRECTORY: u32 = 0x10;
const HEADER: usize = 60;

/// A file reference is a record number (low 48 bits) plus a reuse counter.
/// Only one live file has a given record number, so that is the index id.
fn record_number(reference: u64) -> u64 {
    reference & 0x0000_FFFF_FFFF_FFFF
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsnRecord {
    pub record: Record,
    pub reason: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Upsert(Record),
    Delete(u64),
}

/// Parses a run of records (the output buffer after its leading 8 bytes).
/// Stops at the first malformed one; other record versions are skipped.
pub fn parse_records(mut buf: &[u8]) -> Vec<UsnRecord> {
    let mut out = Vec::new();
    while buf.len() >= HEADER {
        let u16_at = |i: usize| u16::from_le_bytes([buf[i], buf[i + 1]]);
        let u32_at = |i: usize| u32::from_le_bytes(buf[i..i + 4].try_into().unwrap_or_default());
        let u64_at = |i: usize| u64::from_le_bytes(buf[i..i + 8].try_into().unwrap_or_default());

        let length = u32_at(0) as usize;
        if length < HEADER || length > buf.len() {
            break;
        }
        let name_len = u16_at(56) as usize;
        let name_off = u16_at(58) as usize;
        if u16_at(4) == 2 && name_off + name_len <= length {
            let name: Vec<u16> = buf[name_off..name_off + name_len]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            let attrs = u32_at(52);
            let mut flags = 0;
            for (attr, flag) in [
                (ATTR_DIRECTORY, DIR),
                (ATTR_HIDDEN, HIDDEN),
                (ATTR_SYSTEM, SYSTEM),
            ] {
                if attrs & attr != 0 {
                    flags |= flag;
                }
            }
            out.push(UsnRecord {
                record: Record {
                    id: record_number(u64_at(8)),
                    parent: record_number(u64_at(16)),
                    flags,
                    name: String::from_utf16_lossy(&name),
                },
                reason: u32_at(40),
            });
        }
        buf = &buf[length..];
    }
    out
}

/// What a journal record means for the index.
pub fn change_for(r: UsnRecord) -> Option<Change> {
    if r.record.id == ROOT_ID {
        return None;
    }
    if r.reason & REASON_FILE_DELETE != 0 {
        return Some(Change::Delete(r.record.id));
    }
    // The old name of a rename is followed by a record with the new one.
    if r.reason & REASON_RENAME_OLD_NAME != 0 && r.reason & REASON_RENAME_NEW_NAME == 0 {
        return None;
    }
    Some(Change::Upsert(r.record))
}

pub fn apply(index: &mut Index, change: &Change) {
    match change {
        Change::Upsert(r) => index.upsert(r),
        Change::Delete(id) => index.remove(*id),
    }
}

/// Builds a V2 record as Windows lays it out (for tests).
#[cfg(test)]
pub fn encode_v2(frn: u64, parent: u64, reason: u32, attrs: u32, name: &str) -> Vec<u8> {
    let name: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let length = (HEADER + name.len()).next_multiple_of(8);
    let mut b = vec![0u8; length];
    b[0..4].copy_from_slice(&(length as u32).to_le_bytes());
    b[4..6].copy_from_slice(&2u16.to_le_bytes());
    b[8..16].copy_from_slice(&frn.to_le_bytes());
    b[16..24].copy_from_slice(&parent.to_le_bytes());
    b[40..44].copy_from_slice(&reason.to_le_bytes());
    b[52..56].copy_from_slice(&attrs.to_le_bytes());
    b[56..58].copy_from_slice(&(name.len() as u16).to_le_bytes());
    b[58..60].copy_from_slice(&(HEADER as u16).to_le_bytes());
    b[HEADER..HEADER + name.len()].copy_from_slice(&name);
    b
}

#[cfg(test)]
mod tests {
    use super::super::index::tests::sample;
    use super::*;

    /// Sequence number in the top 16 bits, as NTFS does.
    fn frn(n: u64) -> u64 {
        (7 << 48) | n
    }

    #[test]
    fn parses_packed_records() {
        let mut buf = encode_v2(frn(13), frn(12), REASON_FILE_CREATE, ATTR_DIRECTORY, "café");
        buf.extend(encode_v2(
            frn(14),
            frn(5),
            0,
            ATTR_HIDDEN | ATTR_SYSTEM,
            "a.txt",
        ));
        let got = parse_records(&buf);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].record.id, 13);
        assert_eq!(got[0].record.parent, 12);
        assert_eq!(got[0].record.name, "café");
        assert_eq!(got[0].record.flags, DIR);
        assert_eq!(got[0].reason, REASON_FILE_CREATE);
        assert_eq!(got[1].record.flags, HIDDEN | SYSTEM);
        assert_eq!(got[1].record.parent, ROOT_ID);
    }

    #[test]
    fn rejects_truncated_and_unknown_records() {
        let good = encode_v2(1, 5, 0, 0, "ok");
        let mut v3 = encode_v2(2, 5, 0, 0, "v3");
        v3[4] = 3;
        let mut buf = v3;
        buf.extend(&good);
        buf.extend(&encode_v2(3, 5, 0, 0, "cut off")[..64]);
        let got = parse_records(&buf);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].record.name, "ok");
        assert!(parse_records(&[0u8; 64]).is_empty(), "zero length");
    }

    #[test]
    fn journal_create_rename_delete() {
        let mut ix = sample();
        let mut feed = |reason: u32, name: &str, parent: u64| {
            let buf = encode_v2(frn(50), frn(parent), reason, 0, name);
            for c in parse_records(&buf).into_iter().filter_map(change_for) {
                apply(&mut ix, &c);
            }
            ix.path(50)
        };
        assert_eq!(
            feed(REASON_FILE_CREATE, "draft.txt", 12).as_deref(),
            Some("C:\\Users\\me\\kit\\draft.txt")
        );
        // The old-name half of a rename changes nothing.
        assert_eq!(
            feed(REASON_RENAME_OLD_NAME, "draft.txt", 12).as_deref(),
            Some("C:\\Users\\me\\kit\\draft.txt")
        );
        assert_eq!(
            feed(REASON_RENAME_NEW_NAME, "final.txt", 11).as_deref(),
            Some("C:\\Users\\me\\final.txt")
        );
        assert_eq!(feed(REASON_FILE_DELETE, "final.txt", 11), None);
    }
}
