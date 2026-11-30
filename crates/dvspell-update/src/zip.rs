//! A minimal zip reader: stored and deflated entries, no zip64, no encryption.
//! Every entry it returns is checked by the caller against the signed manifest
//! (name and SHA-256), so a malformed archive can only be rejected, never trusted.
use std::io::Read;

fn u16le(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}
fn u32le(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

/// (name with `/` separators, contents) for every file entry; directories are skipped.
pub fn entries(zip: &[u8], max_total: usize) -> Result<Vec<(String, Vec<u8>)>, String> {
    let bad = |m: &str| format!("bad zip: {m}");
    // End of central directory: the last "PK\5\6" within the last 64 KiB + 22 bytes.
    let from = zip.len().saturating_sub(22 + 65_535);
    let eocd = (from..zip.len().saturating_sub(21)).rev().find(|&i| zip[i..i + 4] == *b"PK\x05\x06").ok_or_else(|| bad("no end record"))?;
    let count = u16le(zip, eocd + 10).ok_or_else(|| bad("eocd"))? as usize;
    let mut p = u32le(zip, eocd + 16).ok_or_else(|| bad("eocd"))? as usize;
    let mut out = Vec::new();
    let mut total = 0usize;
    for _ in 0..count {
        if zip.get(p..p + 4) != Some(&b"PK\x01\x02"[..]) {
            return Err(bad("central directory"));
        }
        let flags = u16le(zip, p + 8).ok_or_else(|| bad("cd"))?;
        let method = u16le(zip, p + 10).ok_or_else(|| bad("cd"))?;
        let csize = u32le(zip, p + 20).ok_or_else(|| bad("cd"))? as usize;
        let usize_ = u32le(zip, p + 24).ok_or_else(|| bad("cd"))? as usize;
        let nlen = u16le(zip, p + 28).ok_or_else(|| bad("cd"))? as usize;
        let elen = u16le(zip, p + 30).ok_or_else(|| bad("cd"))? as usize;
        let clen = u16le(zip, p + 32).ok_or_else(|| bad("cd"))? as usize;
        let off = u32le(zip, p + 42).ok_or_else(|| bad("cd"))? as usize;
        let name = zip.get(p + 46..p + 46 + nlen).ok_or_else(|| bad("name"))?;
        let name = String::from_utf8_lossy(name).replace('\\', "/");
        p += 46 + nlen + elen + clen;
        if name.ends_with('/') {
            continue;
        }
        if flags & 1 != 0 || csize == u32::MAX as usize || usize_ == u32::MAX as usize || off == u32::MAX as usize {
            return Err(bad("encrypted or zip64 entry"));
        }
        total += usize_;
        if total > max_total {
            return Err(bad("too large"));
        }
        if zip.get(off..off + 4) != Some(&b"PK\x03\x04"[..]) {
            return Err(bad("local header"));
        }
        let lnlen = u16le(zip, off + 26).ok_or_else(|| bad("lh"))? as usize;
        let lelen = u16le(zip, off + 28).ok_or_else(|| bad("lh"))? as usize;
        let start = off + 30 + lnlen + lelen;
        let raw = zip.get(start..start + csize).ok_or_else(|| bad("data"))?;
        let data = match method {
            0 => raw.to_vec(),
            8 => {
                let mut v = Vec::with_capacity(usize_);
                flate2::read::DeflateDecoder::new(raw).take(usize_ as u64 + 1).read_to_end(&mut v).map_err(|e| bad(&e.to_string()))?;
                v
            }
            m => return Err(bad(&format!("compression method {m}"))),
        };
        if data.len() != usize_ {
            return Err(bad("size mismatch"));
        }
        out.push((name, data));
    }
    Ok(out)
}
