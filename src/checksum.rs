// SPDX-License-Identifier: MIT

//! Checksums a zone asks for, to notice changed programs, settings and maps.
//!
//! The zone knows the bot and lets it in as one. It still asks, and some zones
//! throw out who does not answer.
//!
//! From nullspace, see NOTICE.

use crate::link::word;

/// Largest map file that is read, unpacked.
const MAX_MAP: usize = 8 << 20;
const SIDE: usize = 1024;

/// Of the original game client: a start, and pairs that are mixed in.
type Part = (u32, &'static [(u32, u32)]);
#[rustfmt::skip]
const PROGRAM: [Part; 9] = [
    (0xC98E_D41F, &[(0x0003_E1BC, 0x4243_5942), (0x1D89_5300, 0x6B5C_4032), (0x0046_7E44, 0x516C_7EDA), (0x8B0C_708B, 0x6B3E_3429), (0x5606_74C9, 0xF4E6_B721), (0xE90C_C483, 0x80EC_E15A), (0x728B_CE33, 0x1FC5_D1E6), (0x8B0C_518B, 0x24F1_A96E), (0x030A_E0C1, 0x8858_741B)]),
    (0x9C15_857D, &[(0x0424_448B, 0xCD04_55EE), (0x0000_0727, 0x8D7F_29CD)]),
    (0x824B_9278, &[(0x0000_6590, 0x8E16_169A), (0x8B52_4914, 0x82DC_E03A), (0xFA83_D733, 0xB095_5349), (0xE800_0003, 0x7CFE_3604)]),
    (0xE3F8_D2AF, &[(0x2DE8_5024, 0xBED0_296B), (0x5875_01F8, 0xADA7_0F65)]),
    (0xCB54_D8A0, &[(0x0F00_0001, 0x330F_19FF), (0x9090_90C3, 0xD20F_9F9F), (0x5300_4ADD, 0x5D81_256B), (0x8B00_4B65, 0xA531_2749), (0xB800_4B67, 0x8ADF_8FB1), (0x8901_E283, 0x8EC9_4507), (0x89D2_3300, 0x1FF8_E1DC), (0x108A_004A, 0xC73D_6304), (0x0043_D2D3, 0x6F78_E4FF)]),
    (0x045C_23F9, &[(0x47D8_6097, 0x7CB5_88BD), (0x0000_9286, 0x21D7_00F8), (0xDF8E_0FD9, 0x4279_6C9E), (0x8B00_0003, 0x3AD3_2A21)]),
    (0xB229_A3D0, &[(0x0047_D708, 0x010B_0A91)]),
    (0x466E_55A7, &[(0xC788_0D8B, 0x44CE_7067), (0x0000_00E4, 0x923A_6D44), (0x6400_47D6, 0xA62D_606C), (0x2BD1_F7AE, 0x2F56_21FB), (0x8B0F_74FF, 0x2928_B332)]),
    (0x62CF_369A, &[]),
];

pub fn program(key: u32) -> u32 {
    let mut sum = 0_u32;
    for (at, (start, pairs)) in PROGRAM.iter().enumerate() {
        let mut part = *start;
        for (nth, (or, xor)) in pairs.iter().enumerate() {
            part = part.wrapping_add(or | key);
            // The very last one goes without the key.
            let is_last = at == 7 && nth + 1 == pairs.len();
            part ^= if is_last { *xor } else { xor ^ key };
        }
        sum = sum.wrapping_add(part);
    }
    sum
}

/// Of the message with the settings of an arena, with its type.
pub fn settings(key: u32, message: &[u8]) -> u32 {
    (0..message.len() / 4)
        .filter_map(|at| word(message, at * 4))
        .fold(0, |sum, value| sum.wrapping_add(value ^ key))
}

/// The tiles of a map.
pub struct Map {
    tiles: Vec<u8>,
}

impl Map {
    /// Read a map as a zone sends it: compressed, with an optional picture in
    /// front of the tiles.
    pub fn unpack(packed: &[u8]) -> Option<Self> {
        let limit = MAX_MAP;
        let file = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(packed, limit).ok()?;
        Some(Self::read(&file))
    }

    pub fn read(file: &[u8]) -> Self {
        let start = match (file.starts_with(b"BM"), word(file, 2)) {
            (true, Some(length)) => length as usize,
            _ => 0,
        };
        let mut tiles = vec![0; SIDE * SIDE];
        for tile in file.get(start..).unwrap_or(&[]).as_chunks::<4>().0 {
            let tile = u32::from_le_bytes(*tile);
            let (x, y) = (tile as usize & 0xFFF, tile as usize >> 12 & 0xFFF);
            if x < SIDE && y < SIDE {
                tiles[y * SIDE + x] = (tile >> 24) as u8;
            }
        }
        Self { tiles }
    }

    pub fn checksum(&self, key: u32) -> u32 {
        let begin = key as i32;
        let mut sum = key;
        for y in (begin % 32..SIDE as i32).step_by(32) {
            for x in (begin % 31..SIDE as i32).step_by(31) {
                if x < 0 || y < 0 {
                    continue;
                }
                let tile = self.tiles[y as usize * SIDE + x as usize];
                if (1..=160).contains(&tile) || tile == 171 {
                    sum = sum.wrapping_add(key ^ u32::from(tile));
                }
            }
        }
        sum
    }
}
