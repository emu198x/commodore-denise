//! A steady run must leave exactly what outputting its pixels one at a time
//! would: the same samples, blanking, collisions and saved state.

use emu198x_commodore_denise_aga::DeniseAga;
use emu198x_commodore_denise_ocs::{BlankingRegisters, DeniseChip, SteadyRun, TimingStrobe};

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

    fn word(&mut self) -> u16 {
        let word = self.next() as u16;
        match self.next() % 4 {
            0 => 0,
            1 => word & self.next() as u16,
            _ => word,
        }
    }
}

/// Output one lores pixel as a board does, returning its samples and blanking.
fn ordinary_pixel(
    lisa: &mut DeniseAga,
    x: u16,
    run: SteadyRun,
    registers: BlankingRegisters,
) -> ([u32; 4], [bool; 4]) {
    let blanking = lisa.blanking_for_next_counter((x + 1) & 511, registers);
    let output = if run.retain_playfield {
        DeniseAga::output_pixel_with_retained_playfield
    } else {
        DeniseAga::output_pixel_with_window_levels
    };
    let (bx, by) = (u32::from(x), u32::from(run.beam_y));
    let gates = [run.horizontal_window; 4];
    let dbg = output(lisa, bx, by, bx, by, bx, by, gates, run.vertical_window);
    let pixels = lisa.resolve_output_samples_argb(
        dbg.quad_playfield_color_idx,
        dbg.quad_color_idx,
        dbg.quad_is_sprite,
        4,
    );
    lisa.advance_early_color_output_pipeline();
    lisa.advance_register_output_pipeline();
    let blanked = std::array::from_fn(|i| blanking.contains_output_sample(i as u8, 4));
    (pixels, blanked)
}

/// Drive one Lisa through random lines; return pixels output in steady runs,
/// and how many of those showed something other than their first colour.
fn check(seed: u64) -> [usize; 2] {
    let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut lisa = DeniseAga::new();
    // This raster is 4.5 MB, unused here, and cloned with every run.
    lisa.as_inner_mut().as_inner_mut().framebuffer_raster = Vec::new();
    let mut registers = BlankingRegisters {
        bplcon0: 0x0200,
        hbstrt: 0,
        hbstop: 0,
    };
    for color in 0..32 {
        lisa.write_word(0x180 + color * 2, random.next() as u16);
    }
    let mut counts = [0; 2];
    let mut fetched = 0;
    for line in 0..40u16 {
        if random.one_in(12) {
            lisa.retire_timing_strobe(TimingStrobe::VerticalBlank);
        } else {
            lisa.retire_timing_strobe(TimingStrobe::Horizontal);
        }
        lisa.begin_beam_line();
        if line == 0 || random.one_in(3) {
            // An unwritten BPLCON0 is a power-on state no steady run covers.
            registers.bplcon0 = random.word() | 0x0200;
            lisa.write_word(0x100, registers.bplcon0);
            for register in [0x102, 0x104, 0x106, 0x10C, 0x098, 0x1FC] {
                if random.one_in(2) {
                    lisa.write_word(register, random.word());
                }
            }
            if random.one_in(3) {
                (registers.hbstrt, registers.hbstop) = (random.word(), random.word());
            }
        }
        for sprite in 0..8 {
            if random.one_in(6) {
                lisa.write_sprite_pos(sprite, random.word());
                lisa.write_sprite_ctl(sprite, random.word());
                lisa.write_sprite_data(sprite, random.word());
                lisa.write_sprite_datb(sprite, random.word());
            }
        }
        let open = random.next() as u16 % 200;
        let close = 200 + random.next() as u16 % 260;
        let unit = [8, 16, 32, 64][random.next() as usize % 4];
        let (retain_playfield, vertical_window) = (random.one_in(5), !random.one_in(6));
        let mut x = 0u16;
        while x < 456 {
            if x / unit != fetched {
                fetched = x / unit;
                if (40..400).contains(&x) {
                    for plane in 0..8 {
                        lisa.load_bitplane(plane, random.word());
                        for _ in 0..random.next() % 4 {
                            lisa.push_bpl_fifo(plane, random.word());
                        }
                    }
                    lisa.enable_sprites_from_bpl1dat();
                    lisa.queue_shift_load_from_bpl1dat();
                }
            }
            if random.one_in(40) {
                let color = 0x180 + (random.next() as u16 % 32) * 2;
                lisa.write_color_before_output_tick(color, random.next() as u16);
            }
            let run = SteadyRun {
                beam_x: x,
                beam_y: line,
                horizontal_window: (open..close).contains(&x),
                vertical_window,
                retain_playfield,
            };
            // The caller keeps a run inside one fetch unit and one window level.
            let room = [open, close, 456, (x / unit + 1) * unit]
                .into_iter()
                .filter(|&edge| edge > x)
                .min()
                .unwrap_or(x + 1)
                - x;
            let mut steady = lisa.clone();
            let mut pixels = vec![0; usize::from(room) * 4];
            let (done, blanked) = steady.output_steady_pixels(run, registers, &mut pixels);
            for (step, got) in pixels
                .as_chunks::<4>()
                .0
                .iter()
                .take(done.max(1))
                .enumerate()
            {
                let want = ordinary_pixel(&mut lisa, x + step as u16, run, registers);
                if done != 0 {
                    let at = format!("seed {seed} line {line} pixel {}", x + step as u16);
                    assert_eq!((got, [blanked; 4]), (&want.0, want.1), "{at}");
                }
            }
            if done != 0 {
                assert_eq!(
                    postcard::to_stdvec(&steady).expect("encode"),
                    postcard::to_stdvec(&lisa).expect("encode"),
                    "state after {done} pixels from seed {seed} line {line} pixel {x}"
                );
                lisa = steady;
                let shown = &pixels[..done * 4];
                counts[0] += done;
                counts[1] += shown.iter().filter(|&&pixel| pixel != shown[0]).count();
            }
            x += done.max(1) as u16;
        }
        assert_eq!(lisa.read_clxdat() & 0x8000, 0);
    }
    counts
}

#[test]
fn a_steady_run_matches_the_pixels_output_one_at_a_time() {
    let first = std::env::var("STEADY_SEED").map_or(1, |n| n.parse().expect("a number"));
    let seeds: u64 = 60;
    let mut total = [0; 2];
    for seed in first..first + seeds {
        let counts = check(seed);
        total[0] += counts[0];
        total[1] += counts[1];
    }
    // Guard against a change that makes every run stop at once.
    let all = seeds as usize * 40 * 456;
    assert!(total[0] > all / 4, "only {} of {all} steady", total[0]);
    assert!(total[1] > all / 20, "only {} varied samples", total[1]);
}
