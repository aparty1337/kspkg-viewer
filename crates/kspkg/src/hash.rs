/// Hash the game looks files up by: FNV-1a-64 over the lower-cased path in UTF-16LE,
/// with `\` as the only separator.
pub fn path_hash(path: &str) -> u64 {
    const PRIME: u64 = 0x100_0000_01b3;
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mut buf = [0u16; 2];
    for c in path.chars().flat_map(normalize) {
        for unit in c.encode_utf16(&mut buf) {
            for byte in unit.to_le_bytes() {
                hash = (hash ^ u64::from(byte)).wrapping_mul(PRIME);
            }
        }
    }
    hash
}

fn normalize(c: char) -> impl Iterator<Item = char> {
    let c = if c == '/' { '\\' } else { c };
    c.to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::path_hash;

    #[test]
    fn matches_the_stock_table() {
        let path =
            r"content\tracks\nurburgring\content\objects\way_to_entrance_1\way_to_entrance_10.material";
        assert_eq!(path_hash(path), 0xdcc5_029c_44ae_01ab);
        assert_eq!(path_hash(&path.to_uppercase().replace('\\', "/")), 0xdcc5_029c_44ae_01ab);
    }
}
