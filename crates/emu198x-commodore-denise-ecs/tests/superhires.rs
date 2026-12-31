//! Super-hires on Super Denise: how often words load, and which colour
//! register each pixel shows.
//!
//! The registers follow Commodore, Amiga Hardware Reference Manual, 3rd
//! edition (Addison-Wesley, 1991), Appendix C, "SuperHires Mode and the
//! Denise Color Registers". Which pixels share a register, and which of them
//! show which half of it, come from the A500+ photographs in Dirk Hoffmann's
//! vAmigaTS, Denise/Modes/shres (2026).

use emu198x_commodore_denise_ecs::DeniseEcs;
use emu198x_commodore_denise_ocs::{
    BlankingRegisters, DeniseChip, DeniseOutputPixelDebug, SteadyRun,
};

const NO_BLANKING: BlankingRegisters = BlankingRegisters {
    bplcon0: 0,
    hbstrt: 0,
    hbstop: 0,
};
const SHRES_1_PLANE: u16 = 0x1240;
const SHRES_2_PLANES: u16 = 0x2240;

fn chip(bplcon0: u16) -> DeniseEcs {
    let mut denise = DeniseEcs::new();
    DeniseChip::write_word(&mut denise, 0x0100, bplcon0);
    denise.as_inner_mut().begin_beam_line();
    denise
}

fn output(denise: &mut DeniseEcs, x: u32, window: bool) -> DeniseOutputPixelDebug {
    denise.output_pixel_with_window_levels(x, 0, x, 0, x, 0, [window; 4], true)
}

fn colors(denise: &mut DeniseEcs, dbg: &DeniseOutputPixelDebug) -> [u32; 4] {
    assert_eq!(dbg.output_samples_per_fb_pixel, 4);
    denise.resolve_output_samples_argb(
        dbg.quad_playfield_color_idx,
        dbg.quad_color_idx,
        dbg.quad_is_sprite,
        4,
    )
}

/// The colours of the first lores pixel of a line with these plane words.
fn first_pixel(denise: &mut DeniseEcs, planes: [u16; 2]) -> [u32; 4] {
    for (plane, word) in planes.into_iter().enumerate() {
        denise.load_bitplane(plane, word);
    }
    denise.queue_shift_load_from_bpl1dat();
    let dbg = output(denise, 1, true);
    colors(denise, &dbg)
}

#[test]
fn a_word_follows_the_last_without_a_gap() {
    // Agnus sends plane 1 a word every two colour clocks, which is four lores
    // pixels. In shres00 the two bands are unbroken across the picture.
    let mut denise = chip(SHRES_1_PLANE);
    let words = [0xFFFF_u16, 0xA5C3, 0x0001, 0x8000, 0xFFFF];
    let mut seen = Vec::new();
    for (index, word) in words.into_iter().enumerate() {
        denise.load_bitplane(0, word);
        denise.queue_shift_load_from_bpl1dat();
        for step in 0..4 {
            let dbg = output(&mut denise, 1 + index as u32 * 4 + step, true);
            seen.extend(dbg.quad_playfield_color_idx);
        }
    }
    let sent: Vec<u8> = words
        .into_iter()
        .flat_map(|word| (0..16).rev().map(move |bit| (word >> bit & 1) as u8))
        .collect();
    assert_eq!(seen, sent);
}

#[test]
fn bplcon1_delays_a_word_by_up_to_three_lores_pixels() {
    for scroll in 0..16_u16 {
        let mut denise = chip(SHRES_1_PLANE);
        DeniseChip::write_word(&mut denise, 0x0102, scroll * 0x11);
        denise.load_bitplane(0, 0xFFFF);
        denise.queue_shift_load_from_bpl1dat();
        let first = (0..8)
            .find(|&step| output(&mut denise, 1 + step, true).quad_playfield_color_idx[0] == 1);
        assert_eq!(
            first,
            Some(u32::from(scroll & 3)),
            "BPLCON1 scroll {scroll}"
        );
    }
}

#[test]
fn shres00_shows_solid_color01_then_color11() {
    // Plane 1 repeats 1100 and plane 2 is solid. The A500+ shows red, which
    // is COLOR01, and green, which is COLOR11. Pairs of neighbours would
    // reach COLOR05 and COLOR00, then COLOR15 and COLOR10.
    let mut denise = chip(SHRES_1_PLANE);
    denise.as_inner_mut().set_palette(1, 0x0F00);
    denise.as_inner_mut().set_palette(11, 0x00F0);
    assert_eq!(first_pixel(&mut denise, [0xCCCC, 0]), [0xFFFF_0000; 4]);
    let mut two = chip(SHRES_2_PLANES);
    two.as_inner_mut().palette = denise.as_inner().palette;
    assert_eq!(first_pixel(&mut two, [0xCCCC, 0xFFFF]), [0xFF00_FF00; 4]);
}

#[test]
fn each_register_half_covers_two_neighbouring_pixels() {
    // shramp2: a flat band of $300 has stripes four super-hires pixels
    // apart, and one of $500 (shramp3), whose halves are equal, has none.
    for (color, expected) in [
        (0x0300, [0x00, 0x00, 0xFF, 0xFF]),
        (0x0400, [0x55, 0x55, 0x00, 0x00]),
        (0x0500, [0x55; 4]),
        (0x0600, [0x55, 0x55, 0xAA, 0xAA]),
    ] {
        let mut denise = chip(SHRES_1_PLANE);
        denise.as_inner_mut().set_palette(5, color);
        assert_eq!(
            first_pixel(&mut denise, [0xFFFF, 0]),
            expected.map(|red| 0xFF00_0000 | red << 16),
            "COLOR05 = {color:04X}"
        );
    }
}

/// Load the registers as Commodore's table packs four 6-bit colours.
fn pack(denise: &mut DeniseEcs, base: usize, colors: [u16; 4]) {
    for register in 0..16 {
        let (low, high) = (colors[register & 3], colors[register >> 2]);
        assert_eq!((low | high) & !0x0333, 0);
        denise
            .as_inner_mut()
            .set_palette(base + register, low << 2 | high);
    }
}

fn shown(color: u16) -> u32 {
    let gun = |shift: u16| u32::from(color >> shift & 3) * 0x55;
    0xFF00_0000 | gun(8) << 16 | gun(4) << 8 | gun(0)
}

#[test]
fn commodores_packed_palette_gives_every_pixel_its_own_colour() {
    let playfield = [0x000, 0x123, 0x231, 0x312];
    for codes in 0..256_u16 {
        let code = |pixel: u16| codes >> (pixel * 2) & 3;
        let mut denise = chip(SHRES_2_PLANES);
        pack(&mut denise, 0, playfield);
        let plane = |bit: u16| (0..4).fold(0, |word, at| word | (code(at) >> bit & 1) << (15 - at));
        assert_eq!(
            first_pixel(&mut denise, [plane(0), plane(1)]),
            [0, 1, 2, 3].map(|at| shown(playfield[usize::from(code(at))])),
            "pixels {codes:08b}"
        );
    }
}

#[test]
fn sprites_use_the_upper_sixteen_registers() {
    // Sprite 2 is COLOR20 to COLOR23 elsewhere. In super-hires every sprite
    // shares the four colours packed in the upper sixteen.
    let sprites = [0x000, 0x300, 0x030, 0x003];
    let mut denise = chip(SHRES_2_PLANES);
    pack(&mut denise, 0, [0x111; 4]);
    pack(&mut denise, 16, sprites);
    for pair in 0..4_u8 {
        for code in 1..4_u8 {
            let index = 16 + pair * 4 + code;
            assert_eq!(
                denise.resolve_output_samples_argb([0; 4], [index; 4], [true; 4], 4),
                [shown(sprites[usize::from(code)]); 4]
            );
        }
    }
}

/// The sprite codes of 24 lores pixels, two samples to a 70 ns pixel, with
/// `sprite` at lores 16 and the display window open throughout.
fn sprite_line(bplcon0: u16, sprite: usize, data: u16) -> Vec<bool> {
    let mut denise = chip(bplcon0);
    DeniseChip::write_word(&mut denise, 0x0104, 0x0024);
    denise.write_sprite_pos(sprite, 0x0008);
    denise.write_sprite_ctl(sprite, 0);
    denise.write_sprite_datb(sprite, 0);
    denise.write_sprite_data(sprite, data);
    denise.enable_sprites_from_bpl1dat();
    (0..48)
        .flat_map(|x| {
            let dbg = output(&mut denise, x, true);
            let shown = dbg.quad_is_sprite;
            match dbg.output_samples_per_fb_pixel {
                4 => {
                    assert_eq!((shown[0], shown[2]), (shown[1], shown[3]));
                    [shown[0], shown[2]]
                }
                _ => [shown[0]; 2],
            }
        })
        .collect()
}

#[test]
fn a_sprite_pixel_lasts_half_a_lores_pixel() {
    // spralign draws $F0F0 in lores and $FF00 in super-hires over the same
    // stripes. The A500+ covers one stripe in super-hires where it covers two
    // in lores, and both start at the same place.
    let at = |line: &[bool]| line.iter().position(|&shown| shown);
    let lores = sprite_line(0x1200, 0, 0xF0F0);
    let shres = sprite_line(SHRES_1_PLANE, 0, 0xFF00);
    assert_eq!(lores.iter().filter(|&&shown| shown).count(), 16);
    assert_eq!(shres.iter().filter(|&&shown| shown).count(), 8);
    assert_eq!(at(&shres), at(&lores));

    let start = at(&shres).expect("the sprite shows");
    let word = 0xA5C3_u16;
    let sent: Vec<bool> = (0..16).rev().map(|bit| word >> bit & 1 != 0).collect();
    assert_eq!(
        sprite_line(SHRES_1_PLANE, 0, word)[start..start + 16],
        sent[..]
    );
}

#[test]
fn only_sprites_0_to_3_show() {
    // spralign spaces eight sprites along the line and diwclip1 puts sprites
    // 4 to 7 at the right. Neither photograph shows any of those four.
    for sprite in 0..8 {
        let shown = |bplcon0| sprite_line(bplcon0, sprite, 0xFFFF).contains(&true);
        assert!(shown(0x1200), "sprite {sprite} in lores");
        assert!(shown(0x9200), "sprite {sprite} in hires");
        assert_eq!(shown(SHRES_1_PLANE), sprite < 4, "sprite {sprite}");
    }
}

#[test]
fn the_border_shows_both_halves_of_color00() {
    let mut denise = chip(SHRES_1_PLANE);
    denise.as_inner_mut().set_palette(0, 0x0C30);
    let dbg = output(&mut denise, 1, false);
    assert_eq!(
        colors(&mut denise, &dbg),
        [0xFFFF_0000, 0xFFFF_0000, 0xFF00_FF00, 0xFF00_FF00]
    );
}

#[test]
fn ham_and_dual_playfield_keep_the_ordinary_lookup() {
    for mode in [0x0400, 0x0800] {
        let mut denise = chip(SHRES_1_PLANE | mode);
        denise.as_inner_mut().set_palette(1, 0x0369);
        assert_eq!(
            denise.resolve_output_samples_argb([1; 4], [1; 4], [false; 4], 4),
            [0xFF33_6699; 4],
            "BPLCON0 mode {mode:04X}"
        );
    }
}

#[test]
fn a_steady_run_leaves_superhires_to_the_ordinary_path() {
    let run = SteadyRun {
        beam_x: 100,
        beam_y: 50,
        horizontal_window: true,
        vertical_window: true,
        retain_playfield: false,
    };
    for (bplcon0, taken) in [(0x1200, true), (SHRES_1_PLANE, false)] {
        let mut denise = chip(bplcon0);
        for _ in 0..3 {
            denise.advance_register_output_pipeline();
        }
        let mut out = [0; 16];
        let (drawn, _) = denise.output_steady_pixels(run, NO_BLANKING, &mut out);
        assert_eq!(drawn != 0, taken, "BPLCON0 {bplcon0:04X}");
    }
}
