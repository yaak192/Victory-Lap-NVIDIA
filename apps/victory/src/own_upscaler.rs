//! The title's own upscaler on a Series S too (`VICTORY_UPSCALER=6`, off
//! unless set), for the supported retail image (1.0.2.1).
//!
//! The title picks its upscaler by console (+0x7e93f0, and its per-frame
//! copy +0x5400190): 6, its own temporal pass, as on a Series X; or on a
//! Series S, 7, its FidelityFX path. Here that path stops the Series S
//! profile 30 to 80 s in with 0xc0000094 at +0x28f03e8 (5 runs of 5, a
//! fresh start and saves, 2026-11-27; the Series X profile ran on): the
//! title divides by FidelityFX's jitter phase count there, which comes back
//! 0 (our play builds' base's notes). With the switch both pickers return 6
//! (`mov eax, 6; ret`), as that base does for every run since 2026-11-25
//! (`victory-game`'s "upscaler choice" patches), and the Series S profile
//! renders through the title's own upscaler at its own 2/3 scale.
//!
//! Left out when DLSS, frame generation, `VICTORY_FSR_PATH` or the 1440p
//! output is on: those choose the path themselves (`native_1440p`).
//! Every patched place is checked against the stock bytes first (kept as
//! their hash only: no bytes of the title are in this repository); nothing
//! is written if one differs.

use anyhow::{Context, Result, ensure};
use victory_loader::PreparedImage;

use super::native_1440p::RETAIL_BUILD;

/// A picker: where it starts and the hash of its first six bytes.
struct Picker {
    name: &'static str,
    rva: u32,
    stock: &'static str,
}

const PICKERS: [Picker; 2] = [
    Picker {
        name: "upscaler choice",
        rva: 0x007e_93f0,
        stock: "59defa2d93d274a16cd8a17ae9a0781c0e283f76e0c3bf806365f103d0a6b6bc",
    },
    Picker {
        name: "upscaler choice (the per-frame copy)",
        rva: 0x0540_0190,
        stock: "056848759fb757bfa292bfe7b546396cef1a21105581cae15e4394773a6518fc",
    },
];

/// `mov eax, 6; ret`: the upscaler a Series X uses.
const OWN: [u8; 6] = [0xb8, 0x06, 0x00, 0x00, 0x00, 0xc3];

/// Whether `VICTORY_UPSCALER`'s value asks for this: 6 only.
pub(super) fn parse(value: &str) -> bool {
    value.trim() == "6"
}

/// Whether `VICTORY_UPSCALER=6` is set (an unknown value is said why).
pub(super) fn asked() -> bool {
    let Ok(value) = std::env::var("VICTORY_UPSCALER") else {
        return false;
    };
    let on = parse(&value);
    if !on {
        println!(
            "upscaling      VICTORY_UPSCALER={value} is left out: expected 6 (the title's own upscaler on every console)"
        );
    }
    on
}

/// Makes both of the title's upscaler pickers return 6.
pub(super) fn prepare(image: &mut PreparedImage) -> Result<()> {
    ensure!(
        image.original_hash.to_hex().as_str() == RETAIL_BUILD,
        "the upscaler pickers are only known for the retail build {RETAIL_BUILD}"
    );
    for picker in &PICKERS {
        let stock = blake3::hash(&field(image, picker.rva)?[..]);
        ensure!(
            stock.to_hex().as_str() == picker.stock,
            "unexpected bytes at the {} (+{:#x})",
            picker.name,
            picker.rva
        );
    }
    for picker in &PICKERS {
        *field(image, picker.rva)? = OWN;
    }
    Ok(())
}

fn field(image: &mut PreparedImage, rva: u32) -> Result<&mut [u8; 6]> {
    let offset = image
        .info
        .rva_to_file_offset(rva)
        .context("upscaler picker missing")? as usize;
    image
        .bytes
        .get_mut(offset..offset + 6)
        .context("incomplete upscaler picker")?
        .try_into()
        .context("invalid upscaler picker length")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_six_is_taken() {
        assert!(parse("6"));
        assert!(parse(" 6 "));
        assert!(!parse("7"));
        assert!(!parse("1"));
        assert!(!parse(""));
    }

    /// The code written is the one our play builds' base writes, and both
    /// pickers are different places.
    #[test]
    fn the_code_returns_six() {
        assert_eq!(OWN[0], 0xb8, "mov eax, imm32");
        assert_eq!(u32::from_le_bytes(OWN[1..5].try_into().unwrap()), 6);
        assert_eq!(OWN[5], 0xc3, "ret");
        assert_ne!(PICKERS[0].rva, PICKERS[1].rva);
        assert!(
            PICKERS
                .iter()
                .all(|p| p.stock.len() == 64 && p.stock.bytes().all(|b| b.is_ascii_hexdigit()))
        );
    }

    /// With the retail executable named by `VICTORY_DISPLAY_PROFILE_TEST_IMAGE`
    /// (not part of the repository): both pickers return 6 afterwards, and a
    /// second time is refused. Without it, nothing is checked.
    #[test]
    fn patches_the_retail_pickers() {
        let Some(path) = std::env::var_os("VICTORY_DISPLAY_PROFILE_TEST_IMAGE") else {
            return;
        };
        let bytes = std::fs::read(path).unwrap();
        let mut image = victory_loader::prepare(&bytes).unwrap();
        prepare(&mut image).unwrap();
        for picker in &PICKERS {
            assert_eq!(
                *field(&mut image, picker.rva).unwrap(),
                OWN,
                "{}",
                picker.name
            );
        }
        assert!(prepare(&mut image).is_err());
    }
}
