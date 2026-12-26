//! A steady run on ECS Super Denise must leave exactly what outputting its
//! pixels one at a time would: samples, blanking, collisions and saved state.

#[path = "../../emu198x-commodore-denise-ocs/tests/support/steady.rs"]
mod steady;

use emu198x_commodore_denise_ecs::DeniseEcs;
use steady::{Board, steady_runs_match};

#[test]
fn a_steady_run_matches_the_pixels_output_one_at_a_time() {
    let board = Board {
        blanking: |chip: &mut DeniseEcs, counter, routed| {
            chip.advance_csync_blanking((counter & 1) as u8, routed);
            chip.programmed_hblank_active()
        },
        blanking_settled: |chip, routed| {
            chip.csync_blanking_settled() && chip.csync_blanking().output_level == routed
        },
        registers: &[0x102, 0x104, 0x106, 0x098],
    };
    steady_runs_match(&board, || {
        let mut chip = DeniseEcs::new();
        // This raster is 4.5 MB, unused here, and cloned with every run.
        chip.as_inner_mut().framebuffer_raster = Vec::new();
        chip
    });
}
