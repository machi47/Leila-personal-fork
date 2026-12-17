//! The global illumination's Ultra preset of build 1.0.2.1: its three
//! reflection and GI ranges are empty (both ends 1.0), so the reciprocals of
//! their lengths, which the title computes at each frame reset, are infinite.
//! In the loader's prepared copy of the image (never the file) they take the
//! Medium preset's ranges; Ultra's resolution and ray count stay. Adapted from
//! VIctory Bogdy v2.4.0 (`apps/bogdy/src/gi_ultra.rs`), after aqu1nex
//! (BOGDY #533), Nerr's bogdy-nerr f73e22b and sov87's bogdy-rt-ultra;
//! GPL-3.0-or-later.

/// The build whose table this is (BLAKE3 of the title's file).
pub(crate) const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
/// The table's RVA: four presets (rows) of 0x100 bytes.
pub(crate) const TABLE: u32 = 0x06b4_d760;
const ROW: usize = 0x100;
pub(crate) const SIZE: usize = ROW * 4;
/// The three ranges in a row, four floats each.
const RANGES: [usize; 3] = [0x80, 0x90, 0xa0];
/// Each row's ranges as the build ships them: Ultra's (row 3) are empty.
const SHIPPED: [[f32; 4]; 4] = [[0.5, 1.0, 0.5, 0.5], [0.75, 1.0, 0.75, 0.75], [0.0, 0.25, 0.0, 0.0], [1.0; 4]];

/// Each row's first word as the build ships it: 32 in Low, Medium and High, 8 in Ultra.
const SHIPPED_FIRST: [u32; 4] = [32, 32, 32, 8];

/// Experiment (`CLANCY_GI_ULTRA_SPACING=<16|32>`): Ultra's first word set to `value`, when every
/// row's first word is as shipped; else nothing changes. The word is taken for the screen probes'
/// spacing in pixels: at 8, native 3840x2160 has 480 x 270 = 129,600 probes, twice 65,536, and
/// Ultra draws the lower part of the screen dark there (about half), at 3440x1440 below ~85 %
/// (65,536 of 430 x 180); a probe index of 16 bits fits both. Whether it changed the table.
pub(crate) fn spacing(table: &mut [u8], value: u32) -> bool {
    if table.len() != SIZE || !matches!(value, 16 | 32) {
        return false;
    }
    let first = |table: &[u8], row: usize| u32::from_le_bytes(table[row * ROW..row * ROW + 4].try_into().unwrap());
    if (0..4).any(|row| first(table, row) != SHIPPED_FIRST[row]) {
        return false;
    }
    table[3 * ROW..3 * ROW + 4].copy_from_slice(&value.to_le_bytes());
    true
}

/// Gives Ultra's three ranges the Medium preset's (row 1), when all twelve
/// shipped values are there as expected; else changes nothing. Whether it
/// changed the table.
pub(crate) fn repair(table: &mut [u8]) -> bool {
    if table.len() != SIZE {
        return false;
    }
    for (row, expected) in SHIPPED.iter().enumerate() {
        for range in RANGES {
            for (word, value) in expected.iter().enumerate() {
                let at = row * ROW + range + word * 4;
                if table[at..at + 4] != value.to_le_bytes() {
                    return false;
                }
            }
        }
    }
    for range in RANGES {
        let start = ROW + range;
        table.copy_within(start..start + 16, 3 * ROW + range);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shipped() -> [u8; SIZE] {
        let mut table = [0xa5; SIZE];
        for (row, values) in SHIPPED.iter().enumerate() {
            for range in RANGES {
                for (word, value) in values.iter().enumerate() {
                    let at = row * ROW + range + word * 4;
                    table[at..at + 4].copy_from_slice(&value.to_le_bytes());
                }
            }
        }
        table
    }

    #[test]
    fn only_ultra_s_three_empty_ranges_change() {
        let mut table = shipped();
        let old = table;
        assert!(repair(&mut table));
        for offset in 0..SIZE {
            let expected = if (0x380..0x3b0).contains(&offset) { old[offset - 2 * ROW] } else { old[offset] };
            assert_eq!(table[offset], expected, "{offset:#x}");
        }
        for range in RANGES {
            let at = 3 * ROW + range;
            let read = |i: usize| f32::from_le_bytes(table[i..i + 4].try_into().unwrap());
            assert_eq!((read(at + 4) - read(at)).recip(), 4.0);
        }
        // Once only: the repaired table is not the shipped one.
        let repaired = table;
        assert!(!repair(&mut table));
        assert_eq!(table, repaired);
    }

    #[test]
    fn spacing_sets_only_ultra_s_first_word_of_the_shipped_table() {
        let mut table = shipped();
        for (row, first) in SHIPPED_FIRST.iter().enumerate() {
            table[row * ROW..row * ROW + 4].copy_from_slice(&first.to_le_bytes());
        }
        let old = table;
        assert!(!spacing(&mut table, 8), "only 16 or 32");
        assert!(spacing(&mut table, 16));
        for offset in 0..SIZE {
            let expected = if (3 * ROW..3 * ROW + 4).contains(&offset) { 16u32.to_le_bytes()[offset - 3 * ROW] } else { old[offset] };
            assert_eq!(table[offset], expected, "{offset:#x}");
        }
        // Not twice, and not on a table whose first words are not the shipped ones.
        assert!(!spacing(&mut table, 32));
        let mut other = old;
        other[0] = 16;
        assert!(!spacing(&mut other, 16));
    }

    #[test]
    fn another_or_a_short_table_stays_as_it_is() {
        let mut table = shipped();
        assert!(!repair(&mut table[..SIZE - 1]));
        assert_eq!(table, shipped());
        for row in 0..4 {
            for range in RANGES {
                let mut table = shipped();
                table[row * ROW + range + 15] ^= 0x80;
                let before = table;
                assert!(!repair(&mut table));
                assert_eq!(table, before);
            }
        }
    }
}
