//! Compares steady runs with the same pixels output one at a time, for the
//! chips that output two samples a pixel.

use emu198x_commodore_denise_ocs::{BlankingRegisters, DeniseChip, SteadyRun};

const NO_REGISTERS: BlankingRegisters = BlankingRegisters {
    bplcon0: 0,
    hbstrt: 0,
    hbstop: 0,
};

pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 16
    }

    pub fn one_in(&mut self, n: u64) -> bool {
        self.next().is_multiple_of(n)
    }

    pub fn word(&mut self) -> u16 {
        let word = self.next() as u16;
        match self.next() % 4 {
            0 => 0,
            1 => word & self.next() as u16,
            _ => word,
        }
    }
}

/// How a board drives one chip's blanking.
pub struct Board<C> {
    /// Advance blanking for the tick at a counter position, with the level
    /// Agnus routes, and return the chip's level.
    pub blanking: fn(&mut C, u16, bool) -> bool,
    /// Whether that routed level is already in every stage.
    pub blanking_settled: fn(&C, bool) -> bool,
    pub registers: &'static [u16],
}

/// Output one lores pixel as a board does.
fn ordinary_pixel<C: DeniseChip>(chip: &mut C, x: u16, run: SteadyRun) -> [u32; 2] {
    let (bx, by) = (u32::from(x), u32::from(run.beam_y));
    let gates = [run.horizontal_window; 4];
    let dbg =
        chip.output_pixel_with_window_levels(bx, by, bx, by, bx, by, gates, run.vertical_window);
    let source = |sample: usize| sample * usize::from(dbg.output_samples_per_fb_pixel) / 2;
    let at = [source(0), source(1), 0, 0];
    let pixels = chip.resolve_output_samples_argb(
        at.map(|at| dbg.quad_playfield_color_idx[at]),
        at.map(|at| dbg.quad_color_idx[at]),
        at.map(|at| dbg.quad_is_sprite[at]),
        2,
    );
    chip.advance_early_color_output_pipeline();
    chip.advance_register_output_pipeline();
    [pixels[0], pixels[1]]
}

/// Drive one chip through random lines. Returns pixels output in steady runs,
/// and samples that differed from the first in their run.
fn check<C: DeniseChip>(board: &Board<C>, new: fn() -> C, seed: u64) -> [usize; 2] {
    let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut chip = new();
    for color in 0..32 {
        chip.write_word(0x180 + color * 2, random.next() as u16);
    }
    let mut counts = [0; 2];
    let mut fetched = 0;
    let mut routed = false;
    for line in 0..40u16 {
        chip.begin_beam_line();
        if line == 0 || random.one_in(3) {
            // Hold-and-modify is rare among random values, so ask for it.
            let ham = if random.one_in(3) { 0x6800 } else { 0 };
            chip.set_bplcon0(random.word() & !ham | ham | 0x0200);
            for &register in board.registers {
                if random.one_in(2) {
                    chip.write_word(register, random.word());
                }
            }
        }
        for sprite in 0..8 {
            if random.one_in(6) {
                chip.write_sprite_pos(sprite, random.word());
                chip.write_sprite_ctl(sprite, random.word());
                chip.write_sprite_data(sprite, random.word());
                chip.write_sprite_datb(sprite, random.word());
            }
        }
        let open = random.next() as u16 % 200;
        let close = 200 + random.next() as u16 % 260;
        let unit = [8, 16, 32][random.next() as usize % 3];
        let vertical_window = !random.one_in(6);
        let mut x = 0u16;
        while x < 456 {
            if x / unit != fetched {
                fetched = x / unit;
                if (40..400).contains(&x) {
                    for plane in 0..6 {
                        chip.load_bitplane(plane, random.word());
                    }
                    chip.enable_sprites_from_bpl1dat();
                    chip.queue_shift_load_from_bpl1dat();
                }
            }
            if random.one_in(40) {
                let color = 0x180 + (random.next() as u16 % 32) * 2;
                chip.write_color_before_output_tick(color, random.next() as u16);
            }
            if random.one_in(40) {
                let sprite = random.next() as usize % 8;
                chip.write_sprite_pos(sprite, random.word());
            }
            if random.one_in(60) {
                chip.write_word(0x102, random.word());
            }
            if random.one_in(60) {
                chip.set_bplcon0(random.word() & 0xF000 | 0x0200);
            }
            routed ^= random.one_in(60);
            let run = SteadyRun {
                beam_x: x,
                beam_y: line,
                horizontal_window: (open..close).contains(&x),
                vertical_window,
                retain_playfield: false,
            };
            // The caller keeps a run inside one fetch unit and one window level.
            let room = [open, close, 456, (x / unit + 1) * unit]
                .into_iter()
                .filter(|&edge| edge > x)
                .min()
                .unwrap_or(x + 1)
                - x;
            let mut steady = chip.clone();
            let mut pixels = vec![0; usize::from(room) * 2];
            let (done, blanked) = if (board.blanking_settled)(&steady, routed) {
                steady.output_steady_pixels(run, NO_REGISTERS, &mut pixels)
            } else {
                (0, false)
            };
            for (step, got) in pixels
                .as_chunks::<2>()
                .0
                .iter()
                .take(done.max(1))
                .enumerate()
            {
                let x = x + step as u16;
                let want_blanked = (board.blanking)(&mut chip, x, routed);
                let want = ordinary_pixel(&mut chip, x, run);
                if done != 0 {
                    assert_eq!(
                        (got, blanked),
                        (&want, want_blanked),
                        "seed {seed} line {line} pixel {x}"
                    );
                }
            }
            if done != 0 {
                assert_eq!(
                    postcard::to_stdvec(&steady).expect("encode"),
                    postcard::to_stdvec(&chip).expect("encode"),
                    "state after {done} pixels from seed {seed} line {line} pixel {x}"
                );
                chip = steady;
                let shown = &pixels[..done * 2];
                counts[0] += done;
                counts[1] += shown.iter().filter(|&&pixel| pixel != shown[0]).count();
            }
            x += done.max(1) as u16;
        }
        assert_eq!(chip.read_clxdat() & 0x8000, 0);
    }
    counts
}

pub fn steady_runs_match<C: DeniseChip>(board: &Board<C>, new: fn() -> C) {
    let first = std::env::var("STEADY_SEED").map_or(1, |n| n.parse().expect("a number"));
    let seeds: u64 = 60;
    let mut total = [0; 2];
    for seed in first..first + seeds {
        let counts = check(board, new, seed);
        total[0] += counts[0];
        total[1] += counts[1];
    }
    // Guard against a change that makes every run stop at once.
    let all = seeds as usize * 40 * 456;
    assert!(total[0] > all / 4, "only {} of {all} steady", total[0]);
    assert!(total[1] > all / 20, "only {} varied samples", total[1]);
}
