//! What Lisa shows of a word when BPLCON0 drops its plane partway.
//!
//! Source: the A1200 photographs of `Agnus/DDF/DDF` in Dirk W. Hoffmann's
//! vAmigaTS. The Copper writes BPLCON0 = $0200 during a hires word of $AAAA,
//! and two single lores dots follow the hires stripes. With no further word
//! (`ddf3`, `ddf6`, `ddf10`) the dots are two lores pixels apart. With another
//! word waiting (`hwstop1`, `hwstop2`, `hwstop7`) they are three apart: the
//! copy strobe takes the place of a shift, though no plane is copied.

use emu198x_commodore_denise_aga::DeniseAga;
use emu198x_commodore_denise_ocs::DeniseChip;

/// Lores pixels of one $AAAA word as four samples each, with BPLCON0
/// becoming $0200 so that the serializers see it after six pixels.
fn show(before: u16, next_word: bool) -> String {
    let mut chip = DeniseAga::new();
    chip.set_bplcon0(before);
    chip.begin_beam_line();
    chip.load_bitplane(0, 0xAAAA);
    chip.queue_shift_load_from_bpl1dat();
    let mut shown = String::new();
    for pixel in 0..12 {
        if pixel == 3 {
            chip.sync_bplcon0_input(0x0200);
            if next_word {
                chip.queue_shift_load_from_bpl1dat();
            }
        }
        // As in the photographs, the word starts half a lores word before the
        // comparators next match a scroll of 0 in lores.
        let x = pixel + 9;
        let out = chip.output_pixel_with_beam_and_playfield_gate(x, 0, x, 0, true);
        chip.advance_register_output_pipeline();
        for color in out.quad_playfield_color_idx {
            shown.push(if color != 0 { '#' } else { '.' });
        }
    }
    shown
}

#[test]
fn a_dropped_hires_word_finishes_as_two_lores_dots() {
    let dots = "##..##..##..##..##..##...####....####...........";
    assert_eq!(show(0x9200, false), dots);
}

#[test]
fn a_waiting_word_holds_the_shifters_for_one_pixel() {
    let held = "##..##..##..##..##..##...####.......####........";
    assert_eq!(show(0x9200, true), held);
}
