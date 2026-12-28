//! A steady run on OCS Denise must leave exactly what outputting its pixels
//! one at a time would: samples, blanking, collisions and saved state.

#[path = "support/steady.rs"]
mod steady;

use emu198x_commodore_denise_ocs::DeniseOcs;
use steady::{Board, steady_runs_match};

#[test]
fn a_steady_run_matches_the_pixels_output_one_at_a_time() {
    let board = Board {
        blanking: |chip: &mut DeniseOcs, counter, _| {
            chip.advance_fixed_hblank(counter);
            chip.fixed_hblank_active()
        },
        blanking_settled: |_, _| true,
        registers: &[0x102, 0x104, 0x098],
    };
    steady_runs_match(&board, DeniseOcs::new);
}
