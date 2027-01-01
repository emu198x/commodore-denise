//! What OCS Denise shows of a word when BPLCON0 drops its plane partway.
//!
//! Source: the A500 photographs in Dirk W. Hoffmann's vAmigaTS, all with an
//! 8362 Denise. In `Agnus/DDF/DDF/hwstop1` to `hwstop7` the Copper writes
//! BPLCON0 = $0200 during a word of $AAAA. From lores, the word's last dots
//! still appear. From hires they become a solid dash, then two single lores
//! dots. `Denise/Registers/BPLCON0/hilo` shows the same dash where the plane
//! stays on. The dash is the shifter keeping the hires rate for one more
//! colour clock: each lores pixel takes two bits and shows the first. That
//! accounts for all sixteen bits of the word.

use emu198x_commodore_denise_ocs::{DeniseChip, DeniseOcs};

/// Lores pixels of one $AAAA word, as (first, second) hires halves, with
/// BPLCON0 becoming `after` once `at` of them are out.
fn show(before: u16, after: u16, at: u32, pixels: u32) -> String {
    let mut chip = DeniseOcs::new();
    chip.set_bplcon0(before);
    chip.begin_beam_line();
    chip.load_bitplane(0, 0xAAAA);
    chip.queue_shift_load_from_bpl1dat();
    let mut shown = String::new();
    for pixel in 0..pixels {
        if pixel == at {
            chip.sync_bplcon0_input(after);
        }
        // The comparators match a scroll of 0 for the first pixel.
        let x = pixel + 1;
        let out = chip.output_pixel_with_beam_and_playfield_gate(x, 0, x, 0, true);
        chip.advance_register_output_pipeline();
        for half in 0..2 {
            let sample = half * usize::from(out.output_samples_per_fb_pixel) / 2;
            let lit = out.quad_playfield_color_idx[sample] != 0;
            shown.push(if lit { '#' } else { '.' });
        }
    }
    shown
}

#[test]
fn a_lores_word_finishes_after_its_plane_is_dropped() {
    let whole = "##..##..##..##..##..##..##..##......";
    assert_eq!(show(0x1200, 0x1200, 3, 18), whole);
    assert_eq!(show(0x1200, 0x0200, 3, 18), whole);
}

#[test]
fn a_hires_word_finishes_as_a_dash_and_two_lores_dots() {
    // Three pixels take six bits, the next two take four, and the last six
    // come out in lores. The first of those joins the dash.
    let word = "#.#.#.######..##..##....";
    assert_eq!(show(0x9200, 0x0200, 3, 12), word);
    assert_eq!(show(0x9200, 0x1200, 3, 12), word);
}

#[test]
fn a_word_that_arrives_with_no_planes_is_not_shown() {
    assert_eq!(show(0x0200, 0x0200, 3, 18), ".".repeat(36));
}

#[test]
fn an_unfinished_word_can_be_saved_and_restored() {
    let mut chip = DeniseOcs::new();
    chip.set_bplcon0(0x9200);
    chip.load_bitplane(0, 0xAAAA);
    chip.queue_shift_load_from_bpl1dat();
    chip.output_pixel_with_beam_and_playfield_gate(1, 0, 1, 0, true);
    chip.set_bplcon0(0x0200);
    assert_eq!(chip.unfinished_word(), (1, 2));

    let bytes = postcard::to_stdvec(&chip).expect("encode");
    let mut restored: DeniseOcs = postcard::from_bytes(&bytes).expect("decode");
    restored.set_unfinished_word(chip.unfinished_word());
    for x in 2..12 {
        let [a, b] = [&mut chip, &mut restored].map(|chip| {
            let out = chip.output_pixel_with_beam_and_playfield_gate(x, 0, x, 0, true);
            chip.advance_register_output_pipeline();
            out.quad_playfield_color_idx
        });
        assert_eq!(a, b, "pixel {x}");
    }
}

/// Whether clear planes 1 and 2 are found together in a line that shows a
/// full word of plane 2.
fn planes_collide(after: u16) -> bool {
    let mut chip = DeniseOcs::new();
    chip.set_bplcon0(0x2200);
    chip.write_word(0x098, 0xF0C0);
    chip.begin_beam_line();
    chip.load_bitplane(0, 0x0000);
    chip.load_bitplane(1, 0xFFFF);
    chip.queue_shift_load_from_bpl1dat();
    chip.output_pixel_with_beam_and_playfield_gate(1, 0, 1, 0, true);
    chip.read_clxdat();
    for x in 2..16 {
        if x == 6 {
            chip.sync_bplcon0_input(after);
        }
        let out = chip.output_pixel_with_beam_and_playfield_gate(x, 0, x, 0, true);
        chip.advance_register_output_pipeline();
        assert_ne!(out.quad_playfield_color_idx[0], 0, "pixel {x} is shown");
    }
    chip.peek_clxdat() & 1 != 0
}

#[test]
fn a_dropped_plane_compares_as_clear_while_its_word_finishes() {
    // `Denise/Sprites/collision/sprcoll8` drops two planes near the end of a
    // line like this one. Its A500 photograph shows the whole word, and CLXDAT
    // bit 0 set.
    assert!(!planes_collide(0x2200));
    assert!(planes_collide(0x0200));
}
