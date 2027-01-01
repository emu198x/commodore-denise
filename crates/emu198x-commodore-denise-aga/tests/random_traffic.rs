//! Random register, bitplane and sprite traffic, pinned to fingerprints.
//!
//! Denise takes shorter paths when a lores pixel has no sprite, no bitplane
//! data or no load due. None of them may change a pixel, a collision or a
//! colour. These fingerprints were recorded from the published crates before
//! those paths existed (AGA 0.1.9, ECS and OCS 0.1.8), so a difference is a
//! change in output: re-record only for a deliberate accuracy fix.
//!
//! They were re-recorded when CLXDAT bit 0 stopped latching outside the
//! display window. Every pixel and every other collision bit was unchanged.
//!
//! Super Denise's were re-recorded when super-hires began to load a word every
//! four lores pixels and to pair its colours (emu198x/emu198x#2498), and again
//! when its sprites took their super-hires width. With BPLCON0 bit 6 held clear,
//! the traffic gave the same output as before both times.
//!
//! One of OCS Denise's was re-recorded when its comparators began to see a
//! BPLCON1 write three ticks late (emu198x/emu198x#2687).
//!
//! One each of Lisa's and OCS Denise's was re-recorded when a word began to
//! finish after BPLCON0 dropped its plane (emu198x/emu198x#2815).

use emu198x_commodore_denise_aga::DeniseAga;
use emu198x_commodore_denise_ecs::DeniseEcs;
use emu198x_commodore_denise_ocs::{DeniseChip, DeniseOcs};

const LISA: [u64; 8] = [
    0x1B32_7260_6632_84A5,
    0xF5AD_5A82_FED7_5028,
    0x3C63_9F45_8BDE_FCE5,
    0x7608_A22B_18EE_52F4,
    0x1FA1_6BA1_3E0B_0294,
    0xC71D_1A5C_1650_F785,
    0x5D51_3716_834E_FD1D,
    0x34FF_1FF0_E813_1BDB,
];

const SUPER_DENISE: [u64; 8] = [
    0x21BE_346E_ADF4_5D5D,
    0x85B5_8D5C_CE2A_AD0B,
    0x6FB3_54D7_D239_C03A,
    0x42FB_2012_8CEF_FF96,
    0x3422_8B29_6A95_2F9C,
    0xA307_EB5B_4F63_E3AA,
    0x2F29_1621_E3D9_A15F,
    0xFD40_C08E_EF28_336A,
];

const OCS_DENISE: [u64; 8] = [
    0x4C58_4498_7440_8EC4,
    0x03B8_83BF_D2D6_4C21,
    0x1C4E_58E2_C045_3F7D,
    0x53EC_FC2C_3FFE_FAF1,
    0x3422_8B29_6A95_2F9C,
    0x5B0C_DD77_3F8A_4002,
    0xFEEC_07ED_C015_90F1,
    0x50D1_FC8B_5EEE_02EC,
];

/// Xorshift, so that the traffic is the same on every host.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 16
    }

    fn one_in(&mut self, n: u64) -> bool {
        self.next().is_multiple_of(n)
    }

    /// A word that is often zero or sparse, as display data is.
    fn word(&mut self) -> u16 {
        let word = self.next() as u16;
        match self.next() % 4 {
            0 => 0,
            1 => word & self.next() as u16,
            _ => word,
        }
    }
}

/// FNV-1a over 32-bit values.
struct Fingerprint(u64);

impl Fingerprint {
    fn add(&mut self, value: u32) {
        for byte in value.to_le_bytes() {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3);
        }
    }
}

fn random_control_write<C: DeniseChip>(chip: &mut C, random: &mut Random) {
    let value = random.word();
    match random.next() % 7 {
        0 => {
            chip.sync_bplcon0_input(value);
            chip.write_word(0x100, value);
        }
        1 => chip.write_word(0x102, value),
        2 => chip.write_word(0x104, value),
        3 => chip.write_word(0x106, value),
        4 => chip.write_word(0x098, value),
        5 => chip.write_word(0x10C, value),
        _ => {
            let offset = 0x180 + (random.next() as u16 % 32) * 2;
            if !chip.write_color_before_output_tick(offset, value) {
                chip.write_word(offset, value);
            }
        }
    }
}

fn fingerprint<C: DeniseChip>(seed: u64) -> u64 {
    const LINES: u32 = 12;
    const LORES_PIXELS: u32 = 456;
    let samples = C::OUTPUT_SAMPLES_PER_LORES as usize;
    let lisa = samples == 4;
    let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut print = Fingerprint(0xCBF2_9CE4_8422_2325);
    let mut chip = C::new();
    for color in 0..32u16 {
        chip.write_word(0x180 + color * 2, random.word());
    }
    let busy = random.one_in(3);
    let sprites = random.one_in(2);
    for y in 0..LINES {
        chip.begin_beam_line();
        if y == 0 || random.one_in(3) {
            let control = random.word();
            chip.sync_bplcon0_input(control);
            chip.write_word(0x100, control);
            for register in [0x102, 0x104, 0x106, 0x10C] {
                if random.one_in(2) {
                    chip.write_word(register, random.word());
                }
            }
            if random.one_in(3) {
                chip.write_word(0x102, 0);
            }
        }
        for sprite in 0..8 {
            if sprites && random.one_in(2) {
                chip.write_sprite_pos(sprite, random.word() & 0xFF7F);
                chip.write_sprite_ctl(sprite, random.word());
                chip.write_sprite_data(sprite, random.word());
                chip.write_sprite_datb(sprite, random.word());
            }
        }
        let open = random.next() as u32 % 200;
        let close = 200 + random.next() as u32 % 260;
        let fetch_period = [4, 8, 16, 16][random.next() as usize % 4];
        let extra_words = if lisa { random.next() % 4 } else { 0 };
        for x in 0..LORES_PIXELS {
            if x % fetch_period == 0 && (41..420).contains(&x) {
                for plane in (0..8).rev() {
                    chip.load_bitplane(plane, random.word());
                    for _ in 0..extra_words {
                        chip.push_bpl_fifo(plane, random.word());
                    }
                }
                chip.enable_sprites_from_bpl1dat();
                chip.queue_shift_load_from_bpl1dat();
            }
            if busy && random.one_in(12) {
                random_control_write(&mut chip, &mut random);
            }
            let inside = (open..close).contains(&x);
            let gates = if lisa && (x == open || x == close) {
                let edge = random.next() as usize % 4;
                std::array::from_fn(|sample| (sample >= edge) == inside)
            } else {
                [inside; 4]
            };
            let output = chip.output_pixel_with_window_levels(x, y, x, y, x, y, gates, y % 8 != 7);
            let colors = chip.resolve_output_samples_argb(
                output.quad_playfield_color_idx,
                output.quad_color_idx,
                output.quad_is_sprite,
                samples,
            );
            for sample in 0..samples {
                print.add(colors[sample]);
                print.add(u32::from(output.quad_color_idx[sample]));
                print.add(u32::from(output.quad_is_sprite[sample]));
            }
            print.add(u32::from(output.plane_bits_mask));
            chip.advance_early_color_output_pipeline();
            chip.advance_register_output_pipeline();
        }
        print.add(u32::from(chip.read_clxdat()));
    }
    print.0
}

fn fingerprints<C: DeniseChip>() -> [u64; 8] {
    std::array::from_fn(|seed| fingerprint::<C>(seed as u64 + 1))
}

#[test]
fn lisa_output_is_unchanged() {
    assert_eq!(fingerprints::<DeniseAga>(), LISA);
}

#[test]
fn super_denise_output_is_unchanged() {
    assert_eq!(fingerprints::<DeniseEcs>(), SUPER_DENISE);
}

#[test]
fn ocs_denise_output_is_unchanged() {
    assert_eq!(fingerprints::<DeniseOcs>(), OCS_DENISE);
}
