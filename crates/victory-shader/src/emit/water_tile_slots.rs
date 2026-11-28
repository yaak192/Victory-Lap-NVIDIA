//! `VICTORY_WATER_TILE_SLOTS=1`: on a host of 32-lane waves, the water light's tile-list program
//! takes one list slot per lane.
//!
//! `water_shading:CS_TransmissionVolumetrics_GenerateTiles` (container #1aa247ed3653b616) sorts
//! the water's screen tiles into two lists that the tiled water light (#5dc3b259, #6f225b64)
//! then lights: tiles without lamps from the front of the buffer, tiles with lamps from the
//! back. The console reserves the slots of a whole 64-lane wave in one go: its first lane adds
//! the wave's count to the list's counter, and each lane's slot is its rank among the wave's
//! listing lanes on top of the old count. When the console wave runs as two host waves of 32,
//! the second half's ranks need the first half's lane mask; in that form the second half's
//! tiles were measured landing on slots of the first half (one frame: 79 unlit tiles, 76 of
//! them listed by threads 0-31), and the water had 16 x 16 dark blocks beside lit objects
//! (boats, piers, lamp posts).
//!
//! The rewrite: each listing lane adds 1 to the counter itself and takes the value it held.
//! Every slot is still handed out once and the counters end the same; only the order within a
//! list changes, which the tiled light does not depend on. Nothing of the two appends then
//! needs a lane mask, a first lane or an exchange between the halves.
//!
//! It is done on the console code before translation and only for this program, known by its
//! container digest, its length and a hash of its code: in each append the program's own
//! atomic add, waits and (for the back list) the load of the list's size move to the front,
//! after a move of the constant 1 into the add's data register; the rest of the append becomes
//! `s_nop`. No branch target and nothing after the appends moves.
//!
//! After fxceless/victory-fork cd9355206 (itself after xss3009's "Fix transmission tile
//! allocation on wave32 hosts") and Xeltax's opt-in form of it (b3dc2e51a), GPL-3.0-or-later;
//! written again for this tree. Off unless `VICTORY_WATER_TILE_SLOTS=1`: unset, the program is
//! translated byte for byte as the title has it. The switch is part of the shader cache's key.

use crate::native::{HwStage, NativeProgram};

/// The tile-list container's digest (its bytes 4..20).
pub(super) const CONTAINER: [u8; 16] = [
    0xf5, 0xd1, 0x0c, 0xde, 0x74, 0x33, 0x37, 0x82, 0xf3, 0x0f, 0x9b, 0xb5, 0x56, 0xc0, 0x73, 0xd4,
];
/// Its program's code: length in bytes and FNV-1a 64 of the bytes.
const CODE_LEN: usize = 2112;
const CODE_FNV: u64 = 0x377a_8d97_4fb8_631f;

/// The program's `v_mov_b32 v5, 0`, copied with the constant 1 as its source.
const MOVE_ZERO: usize = 0x6c4;
/// One of the program's `s_nop`s, copied over what an append no longer needs.
const NOP: usize = 0x6d8;

/// One append: the bytes it spans, and the pieces of it that stay (in order).
struct Append {
    span: std::ops::Range<usize>,
    kept: &'static [std::ops::Range<usize>],
}

/// The front list (tiles without lamps): `buffer_atomic_add v5, .., 0 glc`, `s_waitcnt vmcnt(0)`.
const FRONT: Append = Append { span: 0x6a8..0x704, kept: &[0x6dc..0x6e4, 0x6f0..0x6f4] };
/// The back list (tiles with lamps): `buffer_atomic_add v5, .., offset:32 glc`, the load of the
/// list's size, `s_waitcnt vmcnt(0)`, `s_waitcnt lgkmcnt(0)`. The code after it that turns the
/// slot into one from the back stays as it is.
const BACK: Append = Append {
    span: 0x70c..0x774,
    kept: &[0x740..0x748, 0x74c..0x754, 0x75c..0x760, 0x770..0x774],
};

/// `VICTORY_WATER_TILE_SLOTS=1` (off by default).
pub(super) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_WATER_TILE_SLOTS").is_some_and(|v| v == "1"))
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3))
}

/// Whether `native` is, byte for byte, the program the offsets here are of.
fn known(native: &NativeProgram) -> bool {
    native.stage == HwStage::Cs && native.wave64 && native.code.len() == CODE_LEN && fnv1a(&native.code) == CODE_FNV
}

/// Rewrites the two appends of the known program; leaves any other program alone. Returns
/// whether the program changed.
pub(super) fn rewrite(native: &mut NativeProgram) -> bool {
    if !known(native) {
        return false;
    }
    native.code = rewritten(&native.code);
    true
}

/// `code` (of the known length) with both appends taking a slot a lane.
fn rewritten(code: &[u8]) -> Vec<u8> {
    let mut out = code.to_vec();
    let word = |at: usize| -> [u8; 4] { code[at..at + 4].try_into().expect("four bytes") };
    let mut move_one = word(MOVE_ZERO);
    // (the source operand's low byte: 0x80 is the inline constant 0, 0x81 the constant 1)
    move_one[0] |= 1;
    let nop = word(NOP);
    for append in [FRONT, BACK] {
        let mut new = move_one.to_vec();
        for piece in append.kept {
            new.extend_from_slice(&code[piece.clone()]);
        }
        let span = &mut out[append.span];
        debug_assert!(new.len() <= span.len() && span.len() % 4 == 0);
        span[..new.len()].copy_from_slice(&new);
        for w in span[new.len()..].chunks_exact_mut(4) {
            w.copy_from_slice(&nop);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Code of the known length holding the two words the rewrite copies, with each kept piece
    /// filled with its own mark, so that the result can be checked piece by piece.
    fn stand_in() -> Vec<u8> {
        let mut code = vec![0xaa; CODE_LEN];
        code[MOVE_ZERO..MOVE_ZERO + 4].copy_from_slice(&0x7e0a_0280u32.to_le_bytes());
        code[NOP..NOP + 4].copy_from_slice(&0xbf80_0000u32.to_le_bytes());
        for (n, piece) in FRONT.kept.iter().chain(BACK.kept).enumerate() {
            code[piece.clone()].fill(n as u8 + 1);
        }
        code
    }

    #[test]
    fn a_program_that_is_not_the_tile_list_is_left_alone() {
        let code = stand_in();
        let mut native = NativeProgram {
            stage: HwStage::Cs,
            wave64: true,
            vgprs: 32,
            layout: Vec::new(),
            used: Vec::new(),
            io: crate::native::StageIo::Cs(crate::native::ComputeIo { rsrc2: 0, threads: [8, 8, 1] }),
            code: code.clone(),
        };
        assert!(!rewrite(&mut native));
        assert_eq!(native.code, code);
    }

    #[test]
    fn each_append_becomes_an_add_of_one_per_lane_in_the_same_bytes() {
        let before = stand_in();
        let code = rewritten(&before);
        let one = 0x7e0a_0281u32.to_le_bytes();
        let nop = 0xbf80_0000u32.to_le_bytes();
        assert_eq!(code.len(), before.len());
        // front: the move of 1, the add (mark 1), the wait (mark 2), then no-operations
        assert_eq!(&code[0x6a8..0x6ac], &one);
        assert_eq!(&code[0x6ac..0x6b4], &[1; 8]);
        assert_eq!(&code[0x6b4..0x6b8], &[2; 4]);
        assert!(code[0x6b8..0x704].chunks_exact(4).all(|w| w == nop));
        // back: the move, the add (mark 3), the size (mark 4), the two waits (marks 5, 6)
        assert_eq!(&code[0x70c..0x710], &one);
        assert_eq!(&code[0x710..0x718], &[3; 8]);
        assert_eq!(&code[0x718..0x720], &[4; 8]);
        assert_eq!(&code[0x720..0x724], &[5; 4]);
        assert_eq!(&code[0x724..0x728], &[6; 4]);
        assert!(code[0x728..0x774].chunks_exact(4).all(|w| w == nop));
        // nothing outside the two appends changed
        assert_eq!(&code[..0x6a8], &before[..0x6a8]);
        assert_eq!(&code[0x704..0x70c], &before[0x704..0x70c]);
        assert_eq!(&code[0x774..], &before[0x774..]);
    }
}
