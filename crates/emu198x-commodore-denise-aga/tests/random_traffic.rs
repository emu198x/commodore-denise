//! Random register, bitplane and sprite traffic, pinned to fingerprints.
//!
//! Denise takes shorter paths when a lores pixel has no sprite, no bitplane
//! data or no load due. None of them may change a pixel, a collision or a
//! colour. These fingerprints were recorded from the published crates before
//! those paths existed (AGA 0.1.9, ECS and OCS 0.1.8), so a difference is a
//! change in output: re-record only for a deliberate accuracy fix.

use emu198x_commodore_denise_aga::DeniseAga;
use emu198x_commodore_denise_ecs::DeniseEcs;
use emu198x_commodore_denise_ocs::{DeniseChip, DeniseOcs};

const LISA: [u64; 8] = [
    0x3DA8_51B6_55AD_FA54,
    0xA4D7_B803_759F_89BD,
    0x9E84_6547_8D0C_BFA8,
    0x70AB_7D76_D4DB_8D85,
    0xFCE8_FCD6_4AFE_7339,
    0x36B9_A576_85C0_5C9C,
    0xCC00_87F7_85F8_AC35,
    0xC71E_E559_6CA0_64F2,
];

const SUPER_DENISE: [u64; 8] = [
    0x8D2B_FB32_9BA2_0E20,
    0x6FE1_1937_AEF1_1D40,
    0x2D79_71B0_FC47_5DDC,
    0xB594_4458_105E_97E1,
    0x7717_5300_0324_362D,
    0x5F4A_0818_8885_15DF,
    0x49F9_4EC7_23A9_DF7C,
    0x8176_DEF7_79A3_4A01,
];

const OCS_DENISE: [u64; 8] = [
    0xAEC1_4BEA_8E58_EEC9,
    0x4819_0E5E_1FA9_4D7C,
    0x1911_6BA8_4DE4_5660,
    0x3437_FB9F_33F9_DC80,
    0x7717_5300_0324_362D,
    0x5F4A_0818_8885_15DF,
    0xA760_D41B_21D8_B60A,
    0x8E5B_5E2F_EF7F_8DB5,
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
