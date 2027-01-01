//! When a mid-line BPLCON1 write reaches OCS Denise's copy comparators.
//!
//! Source: the A500 photograph of `Denise/Registers/BPLCON1/timing1` in Dirk
//! W. Hoffmann's vAmigaTS, an 8372A Agnus with an 8362 Denise. The Copper
//! returns the scroll from 1-15 to 0 at horizontal position $A1. In both
//! resolutions the word being waited for still arrives with a scroll of 5 and
//! is missed with a scroll of 6. The write reaches the chip just before the
//! comparators reach 3, so they use the old scroll for three more lores pixels.

use emu198x_commodore_denise_ocs::{DeniseChip, DeniseOcs};

/// Comparator position of the first pixel after the write, modulo 8 and 16.
const WRITE_AT: u32 = 3;

/// Whether a word waiting at `old` is copied, when the scroll goes to 0 just
/// before the comparators reach [`WRITE_AT`].
fn word_arrives(bplcon0: u16, old: u16) -> bool {
    let mut chip = DeniseOcs::new();
    chip.set_bplcon0(bplcon0);
    DeniseChip::write_word(&mut chip, 0x102, old * 0x11);
    for _ in 0..3 {
        chip.advance_register_output_pipeline();
    }
    chip.begin_beam_line();
    chip.load_bitplane(0, 0xFFFF);
    chip.queue_shift_load_from_bpl1dat();
    let mut shown = false;
    // The comparators trail the beam by one, and stop short of wrapping to 0.
    for at in 1..8 {
        if at == WRITE_AT {
            DeniseChip::write_word(&mut chip, 0x102, 0);
        }
        let x = at + 1;
        let pixel = chip.output_pixel_with_beam_and_playfield_gate(x, 0, x, 0, true);
        shown |= pixel.plane_bits_mask != 0;
        chip.advance_register_output_pipeline();
    }
    shown
}

#[test]
fn a_scroll_write_reaches_the_comparators_three_lores_pixels_later() {
    for bplcon0 in [0x1200, 0x9200] {
        let arrived: Vec<u16> = (1..8).filter(|&old| word_arrives(bplcon0, old)).collect();
        assert_eq!(arrived, [1, 2, 3, 4, 5], "BPLCON0 ${bplcon0:04X}");
    }
}

#[test]
fn a_held_scroll_can_be_saved_and_restored() {
    let mut chip = DeniseOcs::new();
    DeniseChip::write_word(&mut chip, 0x102, 0x55);
    chip.advance_register_output_pipeline();
    assert_eq!(chip.held_scroll(), Some((0, 2)));

    let mut restored = DeniseOcs::new();
    DeniseChip::write_word(&mut restored, 0x102, 0x55);
    restored.set_held_scroll(chip.held_scroll());
    for left in [Some((0, 1)), None] {
        restored.advance_register_output_pipeline();
        assert_eq!(restored.held_scroll(), left);
    }
}
