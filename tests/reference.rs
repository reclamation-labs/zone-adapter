// SPDX-License-Identifier: MIT

//! Against values that the original code of nullspace gives. It was compiled
//! once, outside of this repository, to get them.

use zone_adapter::checksum::{Map, program, settings};
use zone_adapter::crypt::Cipher;

#[test]
fn the_cipher_is_that_of_the_game() {
    let plain: Vec<u8> = (0..23).map(|at| (at * 11 + 3) as u8).collect();
    let mut core = plain.clone();
    core[..2].copy_from_slice(&[0, 3]);
    for (ours, game, below) in [
        (
            0x8000_1234_u32,
            "03F7DA8B895A81A7533DF6A7900F0D53EB488A5DEEC15A",
            "0003E0E7809C32A9A77B42D35CAD7F1DB3DB4F87B6EBD9",
        ),
        (
            0xF00D_CAFE_u32,
            "03FA3254FD17DA8AA42A52E3C1492237EE712B11F75FAA",
            "0003ED0F5FE87FF28A8C557718FC3932D7DE7626FAF247",
        ),
    ] {
        let cipher = Cipher::agree(ours, ours.wrapping_neg()).unwrap();
        for (message, expected) in [(&plain, game), (&core, below)] {
            let mut data = message.clone();
            cipher.encrypt(&mut data);
            let hex: String = data.iter().map(|b| format!("{b:02X}")).collect();
            assert_eq!(hex, expected);
        }
    }
}

#[test]
fn the_checksums_are_those_of_the_game() {
    for (key, sum) in [
        (0x0000_0001, 0x281D_1A69),
        (0x1234_5678, 0xAAF3_6798),
        (0x7FFF_FFFF, 0x92FE_563F),
        (0xDEAD_BEEF, 0x7463_A3CF),
    ] {
        assert_eq!(program(key), sum);
    }
    // A map with all kinds of tiles, written as a file and read again.
    let mut file = Vec::new();
    for at in 0..1024 * 1024_u32 {
        let tile = at.wrapping_mul(2_654_435_761) >> 24;
        file.extend(((at % 1024) | ((at / 1024) << 12) | (tile << 24)).to_le_bytes());
    }
    let map = Map::read(&file);
    // The same behind a picture.
    let mut bitmap = b"BM".to_vec();
    bitmap.extend(54_u32.to_le_bytes());
    bitmap.resize(54, 9);
    bitmap.extend(&file);
    let behind = Map::read(&bitmap);
    for (key, sum) in [
        (0x0000_0005, 0x0000_D684),
        (0x1234_5678, 0x37C0_0D9F),
        (0x9ABC_DEF0, 0x2467_D58C),
    ] {
        assert_eq!(map.checksum(key), sum);
        assert_eq!(behind.checksum(key), sum);
    }
    assert_eq!(settings(7, &[1, 0, 0, 0, 2, 0, 0, 0]), (1 ^ 7) + (2 ^ 7));
}

#[test]
fn a_strange_map_is_no_problem() {
    for file in [&b""[..], b"B", b"BM", b"BM\xFF\xFF\xFF\xFF", &[0xFF; 1001]] {
        Map::read(file).checksum(99);
        assert!(Map::unpack(file).is_none());
    }
}
