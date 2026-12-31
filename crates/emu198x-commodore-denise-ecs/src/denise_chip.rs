//! [`DeniseChip`] for ECS Super Denise.

use emu198x_commodore_denise_ocs::{
    BlankingRegisters, DeniseChip, DeniseOcs, DeniseOutputPixelDebug, SteadyRun,
};

use crate::DeniseEcs;

// DeniseEcs wraps DeniseOcs via Deref<Target = DeniseOcs>; field
// accesses and method calls dispatch through to the inner OCS core.
impl DeniseChip for DeniseEcs {
    const SUPPORTS_DIWHIGH: bool = true;
    const RESETS_COUNTER_ON_EQUALISATION: bool = true;
    fn new() -> Self {
        DeniseEcs::new()
    }
    /// The caller must see that every blanking stage is settled at the level
    /// Agnus routes: [`DeniseEcs::csync_blanking_settled`].
    fn output_steady_pixels(
        &mut self,
        run: SteadyRun,
        _registers: BlankingRegisters,
        out: &mut [u32],
    ) -> (usize, bool) {
        // Super-hires needs all four samples of a lores pixel at once to
        // choose its colours, which only the ordinary path provides.
        if self.shres_enabled() || !self.output_selectors_settled() {
            return (0, false);
        }
        DeniseOcs::output_steady_run(self, Self::as_inner_mut, run, out);
        (out.len() / 2, self.programmed_hblank_active())
    }
    fn write_word(&mut self, offset: u16, val: u16) {
        // Route through the ECS-aware write so $106 (BPLCON3) lands
        // on the ECS storage; other offsets fall through to OCS.
        DeniseEcs::write_word(self, offset, val);
    }
    fn write_color_before_output_tick(&mut self, offset: u16, value: u16) -> bool {
        // ECS applies COLOR on the early RGA phase. A further board tick
        // made each independently traced Copper colour edge one lores late.
        DeniseEcs::write_word(self, offset, value);
        true
    }
    fn load_bitplane(&mut self, idx: usize, val: u16) {
        self.as_inner_mut().load_bitplane(idx, val);
    }
    fn push_bpl_fifo(&mut self, idx: usize, val: u16) {
        self.as_inner_mut().push_bpl_fifo(idx, val);
    }
    fn queue_shift_load_from_bpl1dat(&mut self) {
        self.as_inner_mut().queue_shift_load_from_bpl1dat();
    }

    fn enable_sprites_from_bpl1dat(&mut self) {
        self.as_inner_mut().enable_sprites_from_bpl1dat();
    }
    fn write_sprite_pos(&mut self, sprite: usize, val: u16) {
        self.as_inner_mut().write_sprite_pos(sprite, val);
    }
    fn write_sprite_ctl(&mut self, sprite: usize, val: u16) {
        self.as_inner_mut().write_sprite_ctl(sprite, val);
    }
    fn write_sprite_data(&mut self, sprite: usize, val: u16) {
        self.as_inner_mut().write_sprite_data(sprite, val);
    }
    fn write_sprite_datb(&mut self, sprite: usize, val: u16) {
        self.as_inner_mut().write_sprite_datb(sprite, val);
    }
    fn begin_beam_line(&mut self) {
        self.as_inner_mut().begin_beam_line();
    }
    fn output_pixel_with_beam_and_playfield_gate(
        &mut self,
        x: u32,
        y: u32,
        beam_x: u32,
        beam_y: u32,
        playfield_visible_gate: bool,
    ) -> DeniseOutputPixelDebug {
        self.as_inner_mut()
            .output_pixel_with_beam_and_playfield_gate(x, y, beam_x, beam_y, playfield_visible_gate)
    }
    fn output_pixel_with_beam_sprite_coords(
        &mut self,
        x: u32,
        y: u32,
        beam_x: u32,
        beam_y: u32,
        spr_beam_x: u32,
        spr_beam_y: u32,
        playfield_visible_gate: bool,
    ) -> DeniseOutputPixelDebug {
        self.as_inner_mut().output_pixel_with_beam_sprite_coords(
            x,
            y,
            beam_x,
            beam_y,
            spr_beam_x,
            spr_beam_y,
            playfield_visible_gate,
        )
    }
    fn output_pixel_with_window_levels(
        &mut self,
        x: u32,
        y: u32,
        beam_x: u32,
        beam_y: u32,
        spr_beam_x: u32,
        spr_beam_y: u32,
        horizontal_gates: [bool; 4],
        vertical_dma_window: bool,
    ) -> DeniseOutputPixelDebug {
        self.as_inner_mut().output_pixel_with_ocs_window_levels(
            x,
            y,
            beam_x,
            beam_y,
            spr_beam_x,
            spr_beam_y,
            horizontal_gates,
            vertical_dma_window,
        )
    }
    fn resolve_color_rgb12(&mut self, color_idx: u8) -> u16 {
        DeniseEcs::resolve_color_rgb12(self, color_idx)
    }
    fn resolve_output_samples_argb(
        &mut self,
        playfield_color_idx: [u8; 4],
        output_color_idx: [u8; 4],
        is_sprite: [bool; 4],
        samples: usize,
    ) -> [u32; 4] {
        if samples == 4 && self.superhires_colors_paired() {
            return self.resolve_superhires_samples(
                playfield_color_idx,
                output_color_idx,
                is_sprite,
            );
        }
        let mut pixels = [0xFF00_0000; 4];
        for (sample, pixel) in pixels.iter_mut().enumerate().take(samples) {
            *pixel = self.resolve_output_sample_argb(
                playfield_color_idx[sample],
                output_color_idx[sample],
                is_sprite[sample],
                sample as u8,
            );
        }
        pixels
    }
    fn advance_register_output_pipeline(&mut self) {
        self.advance_output_selector_pipeline();
    }
    fn palette(&self) -> &[u16; 32] {
        &self.as_inner().palette
    }
    fn interlace_active(&self) -> bool {
        self.as_inner().interlace_active
    }
    fn lof(&self) -> bool {
        self.as_inner().lof
    }
    fn bplcon0(&self) -> u16 {
        self.as_inner().bplcon0
    }
    fn set_bplcon0(&mut self, v: u16) {
        self.as_inner_mut().bplcon0 = v;
    }
    fn set_interlace_active(&mut self, v: bool) {
        self.as_inner_mut().interlace_active = v;
    }
    fn set_lof(&mut self, v: bool) {
        self.as_inner_mut().lof = v;
    }
    fn deniseid(&self) -> u16 {
        DeniseEcs::deniseid(self)
    }
    fn read_clxdat(&mut self) -> u16 {
        self.as_inner_mut().read_clxdat()
    }
    fn peek_clxdat(&self) -> u16 {
        self.as_inner().peek_clxdat()
    }
    /// BPLCON3 BRDRBLNK: "'border area' is blanked instead of color(0)",
    /// and only while ENBPLCN3 (ECSENA, BPLCON0 bit 0) is set (IC spec for
    /// the DENISE, Commodore P/N 252126-01, BPLCON3 and BPLCON0 bit tables).
    /// The border is wherever the playfield is not shown: outside the
    /// display window, or before the line's first BPL1DAT. Without this
    /// override ECS fell back to the OCS default and never blanked (#2500).
    fn border_blanking_for_output(&self, playfield_visible_gate: bool) -> bool {
        self.border_blank_enabled()
            && (!playfield_visible_gate || !self.as_inner().sprite_bpl1dat_enabled())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use emu198x_commodore_denise_ocs::HorizontalDiwComparatorPhase;

    #[test]
    fn ocs_and_ecs_use_current_tick_horizontal_diw_matches() {
        let ocs = DeniseOcs::new();
        let ecs = DeniseEcs::new();

        assert_eq!(
            ocs.horizontal_diw_comparator_phase(),
            HorizontalDiwComparatorPhase::BeforeOutput,
        );
        assert_eq!(
            ecs.horizontal_diw_comparator_phase(),
            HorizontalDiwComparatorPhase::BeforeOutput,
        );
    }

    #[test]
    fn ecs_outputs_manual_bitplanes_while_vertical_dma_is_closed() {
        let mut denise = DeniseEcs::new();
        denise.write_word(0x100, 0x1000);
        denise.write_word(0x110, 0x8000);

        let dbg = DeniseChip::output_pixel_with_window_levels(
            &mut denise,
            1,
            0,
            1,
            0,
            1,
            0,
            [true; 4],
            false,
        );
        assert_eq!(dbg.final_color_idx, 1);
    }

    #[test]
    fn brdrblnk_blanks_the_border_only_with_ecsena() {
        for ecsena in [false, true] {
            for brdrblnk in [false, true] {
                for bpl1dat in [false, true] {
                    for in_window in [false, true] {
                        let mut denise = DeniseEcs::new();
                        denise.as_inner_mut().bplcon0 = 0x1000 | u16::from(ecsena);
                        DeniseChip::write_word(
                            &mut denise,
                            0x0106,
                            if brdrblnk { 0x0020 } else { 0 },
                        );
                        if bpl1dat {
                            denise.as_inner_mut().enable_sprites_from_bpl1dat();
                        }
                        let expected = ecsena && brdrblnk && (!in_window || !bpl1dat);
                        assert_eq!(
                            DeniseChip::border_blanking_for_output(&denise, in_window),
                            expected,
                            "ECSENA={ecsena} BRDRBLNK={brdrblnk} BPL1DAT={bpl1dat} window={in_window}",
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn ecs_live_output_adapter_honors_killehb() {
        let mut denise = DeniseEcs::new();
        denise.as_inner_mut().set_palette(5, 0x0ACE);
        denise.as_inner_mut().bplcon0 = 0x6000; // 6 planes, EHB
        DeniseChip::write_word(&mut denise, 0x0104, 0x0200); // BPLCON2 KILLEHB

        assert_eq!(
            DeniseChip::resolve_output_color_argb(&mut denise, 0x25, 0x25, false),
            0xFFAA_CCEE,
        );
    }
}
