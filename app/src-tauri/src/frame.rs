use serde::Serialize;

use crate::error::Result;

/// Starts a binary answer for the page: `u32` header length, JSON header, padding to 8 bytes. The
/// payload is appended by the caller.
pub fn frame(header: &impl Serialize) -> Result<Vec<u8>> {
    let mut out = vec![0; 4];
    serde_json::to_writer(&mut out, header)?;
    let length = out.len() as u32 - 4;
    out[..4].copy_from_slice(&length.to_le_bytes());
    out.resize(out.len().next_multiple_of(8), 0);
    Ok(out)
}
