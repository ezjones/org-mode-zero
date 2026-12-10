//! A zip writer, store-only.
//!
//! No compression, and that is the design: EPUB requires its `mimetype`
//! entry stored, and a deflate implementation would be a dependency bought to
//! save a few kilobytes on text. Timestamps are fixed (1980-01-01, the zero of
//! the DOS date), so two exports of an unchanged book are the same bytes.

pub struct ZipEntry {
    /// The path inside the archive: forward slashes, never leading.
    pub name: String,
    pub data: Vec<u8>,
}

pub fn crc32(data: &[u8]) -> u32 {
    crc32fast::hash(data)
}

const DOS_TIME: u16 = 0;
const DOS_DATE: u16 = 33; // 1980-01-01
const FLAG_UTF8: u16 = 0x800;

fn u16le(out: &mut Vec<u8>, n: u16) {
    out.extend_from_slice(&n.to_le_bytes());
}
fn u32le(out: &mut Vec<u8>, n: u32) {
    out.extend_from_slice(&n.to_le_bytes());
}

/// Entries are written in the order given: an EPUB puts `mimetype` first.
pub fn zip(entries: &[ZipEntry]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<(&ZipEntry, u32, u32)> = Vec::new();
    for e in entries {
        let crc = crc32(&e.data);
        let offset = out.len() as u32;
        u32le(&mut out, 0x04034b50);
        u16le(&mut out, 20);
        u16le(&mut out, FLAG_UTF8);
        u16le(&mut out, 0); // stored
        u16le(&mut out, DOS_TIME);
        u16le(&mut out, DOS_DATE);
        u32le(&mut out, crc);
        u32le(&mut out, e.data.len() as u32);
        u32le(&mut out, e.data.len() as u32);
        u16le(&mut out, e.name.len() as u16);
        u16le(&mut out, 0);
        out.extend_from_slice(e.name.as_bytes());
        out.extend_from_slice(&e.data);
        central.push((e, crc, offset));
    }
    let cd_start = out.len() as u32;
    for (e, crc, offset) in &central {
        u32le(&mut out, 0x02014b50);
        u16le(&mut out, 20);
        u16le(&mut out, 20);
        u16le(&mut out, FLAG_UTF8);
        u16le(&mut out, 0);
        u16le(&mut out, DOS_TIME);
        u16le(&mut out, DOS_DATE);
        u32le(&mut out, *crc);
        u32le(&mut out, e.data.len() as u32);
        u32le(&mut out, e.data.len() as u32);
        u16le(&mut out, e.name.len() as u16);
        u16le(&mut out, 0); // extra
        u16le(&mut out, 0); // comment
        u16le(&mut out, 0); // disk
        u16le(&mut out, 0); // internal attrs
        u32le(&mut out, 0); // external attrs
        u32le(&mut out, *offset);
        out.extend_from_slice(e.name.as_bytes());
    }
    let cd_size = out.len() as u32 - cd_start;
    u32le(&mut out, 0x06054b50);
    u16le(&mut out, 0);
    u16le(&mut out, 0);
    u16le(&mut out, central.len() as u16);
    u16le(&mut out, central.len() as u16);
    u32le(&mut out, cd_size);
    u32le(&mut out, cd_start);
    u16le(&mut out, 0);
    out
}
