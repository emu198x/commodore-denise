//! Commodore Denise OCS — video output, bitplane shifter, and sprite engine.
//!
//! Denise receives bitplane data from Agnus DMA and shifts it out pixel by
//! pixel, combining with the colour palette to produce each output pixel. The
//! board stores the picture; the chip keeps none.
//!
//! - [`chip`] — the [`DeniseOcs`] core (struct + register dispatch +
//!   shifter + sprite engine).
//! - [`debug`] — debug instrumentation types returned by inspection
//!   helpers (`last_shift_load_debug`, `output_pixel_with_beam`).
//! - [`snapshot_layout`] — reading saves from before version 0.2.

mod chip;
mod debug;
mod denise_chip;
pub mod snapshot_layout;

pub use chip::DeniseOcs;
pub use debug::{
    DeniseBitplaneDiagnosticSnapshot, DeniseDiagnosticSnapshot, DeniseOutputPixelDebug,
    DeniseShiftLoadDebug, DeniseShiftLoadPlaneDebug, DeniseSourcePixelDebug,
    DeniseSpriteDiagnosticSnapshot,
};
pub use denise_chip::{
    BlankingRegisters, DeniseChip, HorizontalBlanking, HorizontalDiwComparatorPhase, SteadyRun,
    TimingStrobe,
};
