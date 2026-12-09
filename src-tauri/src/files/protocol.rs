//! Binary encoding shared by the helper's pipe and the on-disk snapshot.
//!
//! The app says what it already has (a [`Hello`]); the helper then streams
//! [`Message`] frames: `tag u8, length u32, payload`.

use super::index::{Index, Record};
use super::trust;
use super::usn::Change;
use std::io::{self, Read, Write};

const VERSION: u8 = 1;
const MAX_FRAME: usize = 16 << 20;
// 2: older snapshots may hold other users' files, or records nobody checked.
const SNAPSHOT_MAGIC: &[u8; 8] = b"KITFIDX2";

/// How far a volume's index has followed its change journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub letter: u8,
    pub journal_id: u64,
    pub next_usn: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hello {
    /// Index every NTFS volume, resuming from these positions where possible.
    Serve(Vec<Position>),
    /// Ask the helper to exit.
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// A volume follows. Unless `resume`, a full listing replaces what we had.
    Begin {
        position: Position,
        resume: bool,
    },
    Entries {
        letter: u8,
        records: Vec<Record>,
    },
    Changes {
        position: Position,
        changes: Vec<Change>,
    },
    /// The listing (or catch-up) for this volume is complete.
    Ready {
        position: Position,
    },
    /// Every volume has been sent; only live changes follow.
    Idle,
    Heartbeat,
}

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_string())
}

fn take<const N: usize>(r: &mut impl Read) -> io::Result<[u8; N]> {
    let mut b = [0; N];
    r.read_exact(&mut b)?;
    Ok(b)
}

fn u8_from(r: &mut impl Read) -> io::Result<u8> {
    Ok(take::<1>(r)?[0])
}
fn u16_from(r: &mut impl Read) -> io::Result<u16> {
    Ok(u16::from_le_bytes(take(r)?))
}
fn u32_from(r: &mut impl Read) -> io::Result<u32> {
    Ok(u32::from_le_bytes(take(r)?))
}
fn u64_from(r: &mut impl Read) -> io::Result<u64> {
    Ok(u64::from_le_bytes(take(r)?))
}

fn put_position(w: &mut impl Write, p: &Position) -> io::Result<()> {
    w.write_all(&[p.letter])?;
    w.write_all(&p.journal_id.to_le_bytes())?;
    w.write_all(&p.next_usn.to_le_bytes())
}

fn position_from(r: &mut impl Read) -> io::Result<Position> {
    let letter = u8_from(r)?;
    if !letter.is_ascii_uppercase() {
        return Err(bad("drive letter"));
    }
    Ok(Position {
        letter,
        journal_id: u64_from(r)?,
        next_usn: u64_from(r)? as i64,
    })
}

fn put_record(w: &mut impl Write, id: u64, parent: u64, flags: u16, name: &str) -> io::Result<()> {
    w.write_all(&id.to_le_bytes())?;
    w.write_all(&parent.to_le_bytes())?;
    w.write_all(&flags.to_le_bytes())?;
    w.write_all(&(name.len() as u16).to_le_bytes())?;
    w.write_all(name.as_bytes())
}

fn record_from(r: &mut impl Read) -> io::Result<Record> {
    let id = u64_from(r)?;
    let parent = u64_from(r)?;
    let flags = u16_from(r)?;
    let mut name = vec![0; u16_from(r)? as usize];
    r.read_exact(&mut name)?;
    Ok(Record {
        id,
        parent,
        flags,
        name: String::from_utf8(name).map_err(|_| bad("name"))?,
    })
}

pub fn write_hello(w: &mut impl Write, hello: &Hello) -> io::Result<()> {
    let mut b = vec![VERSION];
    match hello {
        Hello::Quit => b.push(1),
        Hello::Serve(positions) => {
            b.extend([0, positions.len().min(26) as u8]);
            for p in positions.iter().take(26) {
                put_position(&mut b, p)?;
            }
        }
    }
    w.write_all(&b)
}

pub fn read_hello(r: &mut impl Read) -> io::Result<Hello> {
    if u8_from(r)? != VERSION {
        return Err(bad("protocol version"));
    }
    match u8_from(r)? {
        1 => Ok(Hello::Quit),
        0 => {
            let n = u8_from(r)?.min(26);
            Ok(Hello::Serve(
                (0..n)
                    .map(|_| position_from(r))
                    .collect::<io::Result<_>>()?,
            ))
        }
        _ => Err(bad("command")),
    }
}

pub fn write_message(w: &mut impl Write, m: &Message) -> io::Result<()> {
    let mut p = Vec::new();
    let tag = match m {
        Message::Begin { position, resume } => {
            put_position(&mut p, position)?;
            p.push(*resume as u8);
            1
        }
        Message::Entries { letter, records } => {
            p.push(*letter);
            p.extend((records.len() as u32).to_le_bytes());
            for r in records {
                put_record(&mut p, r.id, r.parent, r.flags, &r.name)?;
            }
            2
        }
        Message::Changes { position, changes } => {
            put_position(&mut p, position)?;
            p.extend((changes.len() as u32).to_le_bytes());
            for c in changes {
                match c {
                    Change::Upsert(r) => {
                        p.push(0);
                        put_record(&mut p, r.id, r.parent, r.flags, &r.name)?;
                    }
                    Change::Delete(id) => {
                        p.push(1);
                        p.extend(id.to_le_bytes());
                    }
                }
            }
            3
        }
        Message::Ready { position } => {
            put_position(&mut p, position)?;
            4
        }
        Message::Idle => 5,
        Message::Heartbeat => 6,
    };
    w.write_all(&[tag])?;
    w.write_all(&(p.len() as u32).to_le_bytes())?;
    w.write_all(&p)?;
    w.flush()
}

pub fn read_message(r: &mut impl Read) -> io::Result<Message> {
    let tag = u8_from(r)?;
    let len = u32_from(r)? as usize;
    if len > MAX_FRAME {
        return Err(bad("frame too large"));
    }
    let mut payload = vec![0; len];
    r.read_exact(&mut payload)?;
    let p = &mut payload.as_slice();
    Ok(match tag {
        1 => Message::Begin {
            position: position_from(p)?,
            resume: u8_from(p)? != 0,
        },
        2 => {
            let letter = u8_from(p)?;
            let n = u32_from(p)?;
            Message::Entries {
                letter,
                records: (0..n).map(|_| record_from(p)).collect::<io::Result<_>>()?,
            }
        }
        3 => {
            let position = position_from(p)?;
            let n = u32_from(p)?;
            let changes = (0..n)
                .map(|_| match u8_from(p)? {
                    0 => Ok(Change::Upsert(record_from(p)?)),
                    1 => Ok(Change::Delete(u64_from(p)?)),
                    _ => Err(bad("change")),
                })
                .collect::<io::Result<_>>()?;
            Message::Changes { position, changes }
        }
        4 => Message::Ready {
            position: position_from(p)?,
        },
        5 => Message::Idle,
        6 => Message::Heartbeat,
        _ => return Err(bad("tag")),
    })
}

pub fn write_snapshot<'a>(
    w: &mut impl Write,
    volumes: impl ExactSizeIterator<Item = (Position, &'a Index)>,
) -> io::Result<()> {
    w.write_all(SNAPSHOT_MAGIC)?;
    w.write_all(&[volumes.len() as u8])?;
    for (position, index) in volumes {
        put_position(w, &position)?;
        w.write_all(&(index.len() as u32).to_le_bytes())?;
        for e in index.entries() {
            put_record(w, e.id, e.parent, e.flags, index.name(e))?;
        }
    }
    w.flush()
}

pub fn read_snapshot(r: &mut impl Read) -> io::Result<Vec<(Position, Index)>> {
    if &take::<8>(r)? != SNAPSHOT_MAGIC {
        return Err(bad("not a Wisp file index"));
    }
    (0..u8_from(r)?.min(26))
        .map(|_| {
            let position = position_from(r)?;
            let mut index = Index::default();
            for _ in 0..u32_from(r)? {
                let record = record_from(r)?;
                if trust::valid_record(&record, position.letter) {
                    index.upsert(&record);
                }
            }
            Ok((position, index))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::index::tests::{rec, sample};
    use super::*;

    const P: Position = Position {
        letter: b'C',
        journal_id: 9,
        next_usn: 1234,
    };

    #[test]
    fn messages_round_trip() {
        let messages = [
            Message::Begin {
                position: P,
                resume: true,
            },
            Message::Entries {
                letter: b'C',
                records: vec![rec(1, 5, "é.txt", 1)],
            },
            Message::Changes {
                position: P,
                changes: vec![Change::Upsert(rec(2, 5, "b", 0)), Change::Delete(1)],
            },
            Message::Ready { position: P },
            Message::Idle,
            Message::Heartbeat,
        ];
        let mut wire = Vec::new();
        for m in &messages {
            write_message(&mut wire, m).unwrap();
        }
        let r = &mut wire.as_slice();
        for m in &messages {
            assert_eq!(&read_message(r).unwrap(), m);
        }
        assert!(read_message(r).is_err(), "end of stream");

        for hello in [Hello::Serve(vec![P]), Hello::Quit] {
            let mut b = Vec::new();
            write_hello(&mut b, &hello).unwrap();
            assert_eq!(read_hello(&mut b.as_slice()).unwrap(), hello);
        }
    }

    #[test]
    fn snapshot_round_trips_and_rejects_junk() {
        let ix = sample();
        let mut b = Vec::new();
        write_snapshot(&mut b, [(P, &ix)].into_iter()).unwrap();
        let back = read_snapshot(&mut b.as_slice()).unwrap();
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].0, P);
        assert_eq!(back[0].1.len(), ix.len());
        assert_eq!(back[0].1.path(13), ix.path(13));
        assert!(read_snapshot(&mut &b[..b.len() - 3]).is_err());
        assert!(read_snapshot(&mut &b"nonsense"[..]).is_err());
    }
}
