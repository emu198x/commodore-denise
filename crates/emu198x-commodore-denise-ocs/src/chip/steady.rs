//! Several OCS or ECS lores pixels at once, where nothing but the bitplane
//! shifters can change from one to the next.

use super::DeniseOcs;
use crate::{DeniseChip, SteadyRun};

/// Most pixels [`DeniseOcs::pass_quiet_pixels`] takes at once: a full shifter.
const MOST_PIXELS: usize = 16;

impl DeniseOcs {
    /// Output a run of lores pixels whose registers, window and blanking hold,
    /// two samples each, as if each had been output in turn. `chip` finds this
    /// core inside the chip whose colours to use.
    pub fn output_steady_run<C: DeniseChip>(
        chip: &mut C,
        core: impl Fn(&mut C) -> &mut Self,
        run: SteadyRun,
        out: &mut [u32],
    ) {
        let sprites_open = run.horizontal_window && run.vertical_window;
        // Repeating an index repeats its colour, even in hold-and-modify, where
        // it sets the same component to the same value again.
        let mut last = None;
        let pixels = out.as_chunks_mut::<2>().0;
        let mut done = 0;
        while done < pixels.len() {
            let beam_x = u32::from(run.beam_x) + done as u32;
            let mut colors = [[0; 2]; MOST_PIXELS];
            let most = MOST_PIXELS.min(pixels.len() - done);
            let quiet = core(chip).pass_quiet_pixels(
                beam_x,
                u32::from(run.beam_y),
                run.horizontal_window,
                sprites_open,
                &mut colors[..most],
            );
            for (pixel, colors) in pixels[done..].iter_mut().zip(&colors[..quiet]) {
                for (sample, &color) in pixel.iter_mut().zip(colors) {
                    *sample = match last {
                        Some((held, argb)) if held == color => argb,
                        _ => chip.resolve_color_argb(color),
                    };
                    last = Some((color, *sample));
                }
            }
            done += quiet;
            if quiet == 0 {
                let y = u32::from(run.beam_y);
                let composed = core(chip).output_pixel_with_ocs_window_levels(
                    beam_x,
                    y,
                    beam_x,
                    y,
                    beam_x,
                    y,
                    [run.horizontal_window; 4],
                    run.vertical_window,
                );
                let sources = usize::from(composed.output_samples_per_fb_pixel);
                let source = |sample| sample * sources / 2;
                let resolved = chip.resolve_output_samples_argb(
                    [0, 1, 0, 0].map(|at| composed.quad_playfield_color_idx[source(at)]),
                    [0, 1, 0, 0].map(|at| composed.quad_color_idx[source(at)]),
                    [0, 1, 0, 0].map(|at| composed.quad_is_sprite[source(at)]),
                    2,
                );
                pixels[done].copy_from_slice(&resolved[..2]);
                done += 1;
                last = None;
            }
        }
    }

    /// How many ticks the fixed blanking level holds before the tick that
    /// compares it, for the pixel at `beam_x` and those after it.
    pub(crate) fn fixed_hblank_ticks_until_edge(beam_x: u16) -> usize {
        let next = beam_x + 1;
        // The counter wraps at 512, where the ordinary path takes over.
        [0x0F, 0x5D, 511]
            .into_iter()
            .find(|&edge| edge >= next)
            .map_or(0, |edge| usize::from(edge - next))
    }

    /// Output pixels while no sprite shows and no word is copied to the
    /// shifters after the first, as colour indexes for two samples each.
    /// Returns how many; zero means the next pixel needs the ordinary path.
    fn pass_quiet_pixels(
        &mut self,
        beam_x: u32,
        beam_y: u32,
        playfield_open: bool,
        sprites_open: bool,
        colors: &mut [[u8; 2]],
    ) -> usize {
        let most = colors
            .len()
            .min(self.pixels_without_sprites(beam_x, beam_y));
        // Super Denise's superhires, and states only tests set up.
        if most == 0
            || self.bplcon0 & 0x0040 != 0
            || self.bplcon0 == 0
            || self.bpl_shift_delay != [0; 8]
            || self.bpl_fifo_len != [0; 8]
            || self.deferred_shift_load_after_source_pixels.is_some()
        {
            return 0;
        }
        let comparator_phase = (beam_x as u16).wrapping_sub(1);
        self.apply_pending_shift_load_if_due(comparator_phase);
        if self.shift_count != 0 && self.bpl_shift_count == [0; 8] {
            return 0;
        }
        let pixels = most.min(self.pixels_until_shift_load(comparator_phase));

        // What stepping each sprite would leave.
        self.spr_current_code = [0; 8];
        for (count, armed) in self.spr_shift_count.iter_mut().zip(self.spr_armed) {
            if !armed {
                *count = 0;
            }
        }
        self.sprite_runtime_beam_x = beam_x + pixels as u32 - 1;

        let hires = self.bplcon0 & 0x8000 != 0;
        let sources = pixels << u32::from(hires);
        let mut planes = [0u8; MOST_PIXELS * 2];
        self.shift_all_planes(&mut planes[..sources]);

        let mut last = None;
        for (index, &bits) in planes[..sources].iter().enumerate() {
            let color = match last {
                Some((held, color)) if held == bits => color,
                _ => {
                    self.latch_collisions(if sprites_open { bits } else { 0 }, 0);
                    if playfield_open {
                        self.compose_playfield_pixel(
                            usize::from(bits),
                            Self::playfield_code(bits),
                            Self::playfield_code(bits >> 1),
                            8,
                        )
                        .visible_color_idx as u8
                    } else {
                        0
                    }
                }
            };
            last = Some((bits, color));
            if hires {
                colors[index / 2][index % 2] = color;
            } else {
                colors[index] = [color; 2];
            }
        }
        pixels
    }

    /// How many pixels from `beam_x` pass before any sprite has one to show or
    /// loads its shifter.
    fn pixels_without_sprites(&self, beam_x: u32, beam_y: u32) -> usize {
        if !self.sprite_runtime_line_valid
            || self.sprite_runtime_beam_y != beam_y
            || self.sprite_runtime_beam_x + 1 != beam_x
            || self.spr_pos_dirty != [false; 8]
        {
            return 0;
        }
        let mut pixels = usize::MAX;
        for sprite in 0..8 {
            if !self.spr_armed[sprite] {
                continue;
            }
            if self.spr_shift_count[sprite] != 0 {
                return 0;
            }
            let start = u32::from(Self::sprite_hstart(
                self.spr_pos_display[sprite],
                self.spr_ctl[sprite],
            ));
            if let Some(distance) = start.checked_sub(beam_x) {
                pixels = pixels.min(distance as usize);
            }
        }
        pixels
    }

    /// How many pixels, counting the one at `comparator_phase`, come out before
    /// a waiting word is copied to the shifters.
    fn pixels_until_shift_load(&self, comparator_phase: u16) -> usize {
        let (odd_scroll, even_scroll, _) = self.bplcon1_scrolls_for_current_mode();
        let mask = self.bitplane_scroll_mask();
        [
            (self.bpl_pending_copy_odd_planes, odd_scroll),
            (self.bpl_pending_copy_even_planes, even_scroll),
        ]
        .into_iter()
        .filter(|&(waiting, _)| waiting)
        .map(|(_, scroll)| usize::from(scroll.wrapping_sub(comparator_phase as u8) & mask))
        .min()
        .unwrap_or(usize::MAX)
    }

    /// Shift every shown plane once for each entry of `out`, which receives
    /// one bit for each plane.
    fn shift_all_planes(&mut self, out: &mut [u8]) {
        if self.shift_count == 0 {
            return;
        }
        for plane in 0..self.num_bitplanes() {
            let count = &mut self.bpl_shift_count[plane];
            let steps = out.len().min(usize::from(*count));
            let mut word = self.bpl_shift[plane];
            if word != 0 {
                for bits in &mut out[..steps] {
                    *bits |= ((word >> 15) as u8) << plane;
                    word <<= 1;
                }
                self.bpl_shift[plane] = word;
            }
            *count -= steps as u8;
        }
        self.shift_count = self.bpl_shift_count.iter().copied().max().unwrap_or(0);
    }
}
