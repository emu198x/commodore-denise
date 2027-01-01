//! `DeniseOcs` — the OCS Denise chip core.
//!
//! Owns the bitplane shifter, sprite engine and palette resolution. It keeps
//! no picture: each output call returns its pixels for the board to store.

use serde::{Deserialize, Serialize};
use serde_big_array::BigArray;

mod steady;

use crate::debug::{
    DeniseBitplaneDiagnosticSnapshot, DeniseDiagnosticSnapshot, DeniseOutputPixelDebug,
    DeniseShiftLoadDebug, DeniseShiftLoadPlaneDebug, DeniseSourcePixelDebug,
    DeniseSpriteDiagnosticSnapshot,
};
use crate::snapshot_layout::RemovedRaster;

/// First line on which sprite DMA runs (HRM, "Sprite Hardware Details").
const FIRST_SPRITE_DMA_LINE: u16 = 0x14;

fn deserialize_scroll_cursor<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<u16, D::Error> {
    let cursor = u16::deserialize(deserializer)?;
    if cursor >= 512 {
        return Err(serde::de::Error::custom(
            "invalid Lisa serial scroll cursor",
        ));
    }
    Ok(cursor)
}

fn deserialize_serial_phase<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
    let phase = u8::deserialize(d)?;
    if phase >= 4 {
        return Err(serde::de::Error::custom("invalid Lisa serial clock phase"));
    }
    Ok(phase)
}

fn deserialize_pending_tail_lengths<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<[u8; 8], D::Error> {
    let lengths = <[u8; 8] as Deserialize>::deserialize(d)?;
    if lengths.iter().any(|&length| length > 3) {
        return Err(serde::de::Error::custom(
            "invalid Lisa pending fetch-tail length",
        ));
    }
    Ok(lengths)
}

#[derive(Clone, Serialize, Deserialize)]
pub struct DeniseOcs {
    pub palette: [u16; 32],
    /// AGA 256-entry 24-bit palette (0x00RRGGBB).
    #[serde(with = "BigArray")]
    pub palette_24: [u32; 256],
    /// Holds the place of the removed raster framebuffer in old saved states.
    removed_raster: RemovedRaster,
    /// Whether interlace mode (BPLCON0 LACE) is active.
    pub interlace_active: bool,
    /// Long frame flag — toggles each frame when interlace is active.
    pub lof: bool,
    /// OCS fixed HBLANK latch, clocked by the OCS board's Denise counter.
    /// Enhanced boards supply their own blanking signals.
    fixed_hblank_active: bool,
    /// Maximum bitplane count: 6 for OCS/ECS, 8 for AGA.
    ///
    /// Controls whether BPLCON0 bit 4 extends the BPU field to 4 bits (8 planes).
    /// Set at construction time by the outermost chipset wrapper.
    pub max_bitplanes: u8,
    pub bpl_data: [u16; 8],  // Holding latches: written by DMA
    pub bpl_shift: [u16; 8], // Shift registers: loaded from latches on BPL1DAT write
    pub shift_count: u8,     // Pixels remaining in shift register (0 -> output COLOR00)
    bpl_shift_count: [u8; 8],
    // Lisa's 16/32-bit modes share a physical 32-bit register. Narrow
    // output taps bit15; shifting retains bits above that tap for widening.
    bpl_shift_32: [u32; 8],
    bpl_shift_delay: [u8; 8],
    bpl_prev_data: [u16; 8],
    bpl_pending_data: [u16; 8],
    bpl_pending_tail: [[u16; 3]; 8],
    #[serde(deserialize_with = "deserialize_pending_tail_lengths")]
    bpl_pending_tail_len: [u8; 8],
    // Pending parallel-load flags for odd/even numbered bitplanes (BPL1/3/5 and BPL2/4/6).
    bpl_pending_copy_odd_planes: bool,
    bpl_pending_copy_even_planes: bool,
    bpl_scroll_pending_line: bool,
    pub bplcon0: u16,
    pub bplcon1: u16,
    /// The scroll the 8362's copy comparators still use after a BPLCON1 write,
    /// and for how many more output ticks. A save carries it separately
    /// ([`DeniseOcs::held_scroll`]), so that the chip's own layout holds.
    #[serde(skip)]
    held_scroll: Option<(u16, u8)>,
    /// How many planes the shifters still serve because BPLCON0 dropped some
    /// of them during a word. A save carries this separately
    /// ([`DeniseOcs::unfinished_word`]), so that the chip's own layout holds.
    #[serde(skip)]
    finishing_planes: u8,
    /// Output ticks for which the 8362 still shifts two bits for each lores
    /// pixel, after BPLCON0 left hires.
    #[serde(skip)]
    hires_clock_ticks: u8,
    /// Lisa normal-stage scroll selector; the register mirror stays immediate.
    pub bitplane_scroll_selector: u16,
    pub bplcon2: u16,
    /// Lisa's fetch-width selector; OCS/ECS leave this at zero.
    pub bitplane_fmode: u16,
    /// Lisa serial history retained in the version-53 snapshot layout.
    bitplane_output_stage: [[(usize, u8, u8, u8); 16]; 32],
    #[serde(deserialize_with = "deserialize_scroll_cursor")]
    bitplane_output_cursor: u16,
    // Native-period accumulator survives resolution changes; parallel copies
    // restart it. This matches WinUAE's continuous bplshiftcnt clock.
    #[serde(deserialize_with = "deserialize_serial_phase")]
    bitplane_serial_phase: u8,
    #[serde(deserialize_with = "deserialize_serial_phase")]
    bitplane_serial_phase_even: u8,
    bitplane_serial_sample: (usize, u8, u8, u8),
    /// BPLCON4 ($10C): bits 15-8 BPLAM (bitplane colour XOR), bits 7-4
    /// ESPRM (even-sprite colour base), bits 3-0 OSPRM (odd-sprite base).
    ///
    /// This is AGA composition state stored in the shared rendering core.
    /// It resets to `$0011` per Minimig `denise.v`, matching the hard-wired
    /// OCS/ECS sprite colour range. OCS and ECS register dispatch leave it
    /// unchanged because neither chipset decodes BPLCON4; the AGA wrapper
    /// writes it directly.
    pub bplcon4: u16,
    pub clxcon: u16,
    /// Lisa's BP7/BP8 collision enables and match values. Only the AGA
    /// wrapper decodes CLXCON2 writes; OCS/ECS retain the reset value.
    pub clxcon2: u16,
    pub clxdat: u16,
    pub spr_pos: [u16; 8],
    /// Shadow sprite position for the display comparator: trails spr_pos
    /// by one pixel step to model hardware pipeline delay.
    spr_pos_display: [u16; 8],
    /// Flags indicating a position write happened since the last pixel step.
    spr_pos_dirty: [bool; 8],
    pub spr_ctl: [u16; 8],
    /// The last SPRxPOS/SPRxCTL pair that armed each sprite (VSTART and VSTOP
    /// apart). Sprite DMA ends every sprite by loading the next pair, often
    /// the 0/0 terminator, so the live registers read empty for most of a
    /// frame; this keeps where the sprite was last shown. Observation only:
    /// nothing reads it back into the display, so it is not saved.
    #[serde(skip)]
    spr_last_shown: [(u16, u16); 8],
    /// How many times each sprite has been armed, wrapping. Sprite DMA arms a
    /// displayed sprite every frame, so a count that stops moving means the
    /// sprite is no longer shown and `spr_last_shown` is stale.
    #[serde(skip)]
    spr_shown_count: [u32; 8],
    pub spr_data: [u64; 8],
    pub spr_datb: [u64; 8],
    pub spr_armed: [bool; 8],
    spr_shift_data: [u64; 8],
    spr_shift_datb: [u64; 8],
    spr_shift_count: [u8; 8],
    /// Sprite pixel width: 16 (OCS/ECS), 32, or 64 (AGA via FMODE bits 3-2).
    pub spr_width: u8,
    spr_current_code: [u8; 8],
    /// Lisa's retained serial sprite code, before priority and collision.
    /// On Super Denise in super-hires, the first of the lores pixel's two
    /// sprite codes; `spr_current_code` is then the second.
    spr_output_stage: [u8; 8],
    /// Lisa's independent 35 ns serializer: held code, clock countdown and
    /// saved output history. The load stage lasts one lores period; the
    /// held code then contributes directly to composition and collisions.
    spr_sample_hold: [u8; 8],
    spr_sample_phase: [u8; 8],
    spr_sample_delay: [u8; 8],
    /// Whether a BPL1DAT arrival has enabled sprite contribution on the
    /// current beam line. Sprite shifters continue to advance while this is
    /// false, but their pixels and collision bits remain hidden.
    sprite_bpl1dat_enabled: bool,
    /// Cumulative count of output pixels each sprite has contributed to
    /// the composited display (a sprite group rendered a non-transparent
    /// pixel inside the display window). A query/diagnostic surface for
    /// confirming a sprite is actually drawing — see `sprite_pixels_rendered`.
    spr_pixels_rendered: [u64; 8],
    sprite_runtime_line_valid: bool,
    sprite_runtime_beam_x: u32,
    sprite_runtime_beam_y: u32,
    last_shift_load_debug: DeniseShiftLoadDebug,
    deferred_shift_load_after_source_pixels: Option<u8>,
    /// HAM mode: previous pixel's 12-bit RGB (for hold-and-modify).
    /// Reset to COLOR00 at the start of each scanline.
    ham_prev_rgb: u16,
    /// HAM8 mode: previous pixel's 24-bit RGB (0x00RRGGBB).
    /// Reset to palette_24[0] at the start of each scanline.
    pub ham_prev_rgb24: u32,
    /// AGA bitplane FIFO for wider FMODE fetches — the tail words of the
    /// *currently displayed* group. A 64-bit fetch is one word in the
    /// shift register plus up to three here, popped as the shift register
    /// drains. `bpl_fifo_len` tracks fill level.
    bpl_fifo: [[u16; 4]; 8],
    bpl_fifo_len: [u8; 8],
    /// Staging latch for a wide fetch's tail words (1..=3). Filled at
    /// fetch time by `push_bpl_fifo`, then moved into `bpl_fifo` atomically
    /// when the group's first word commits to the shift register. This
    /// keeps the FIFO synced to the shift-load: the next group's fetch
    /// overlaps the current group's *display*, so writing the live FIFO at
    /// fetch time would corrupt the still-draining group (whole-word colour
    /// errors). Staging defers the handoff to the commit boundary.
    bpl_fetch_tail: [[u16; 3]; 8],
    bpl_fetch_tail_len: [u8; 8],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct SpritePixel {
    palette_idx: usize,
    sprite_group: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum PlayfieldId {
    Pf1,
    Pf2,
}

/// Colour index, each playfield's code, and one bit for each plane.
type PlayfieldSample = (usize, u8, u8, u8);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct PlayfieldPixel {
    visible_color_idx: usize,
    front_playfield: Option<PlayfieldId>,
}

impl DeniseOcs {
    pub fn num_bitplanes(&self) -> usize {
        if self.max_bitplanes > 6 {
            // AGA: 4-bit BPU from bits 14-12 (3 bits) + bit 4 (extra high bit).
            let bpu_hi3 = ((self.bplcon0 >> 12) & 0x7) as usize;
            let bpu_bit3 = ((self.bplcon0 >> 4) & 0x1) as usize;
            let bpu = (bpu_bit3 << 3) | bpu_hi3;
            bpu.min(self.max_bitplanes as usize)
        } else {
            (((self.bplcon0 >> 12) & 0x7) as usize).min(6)
        }
    }

    /// How many planes the shifters serve: those BPLCON0 selects, and those it
    /// has dropped that still have part of a word to show.
    fn shifting_planes(&self) -> usize {
        self.num_bitplanes().max(usize::from(self.finishing_planes))
    }

    /// The planes whose bits the collision logic sees.
    fn planes_compared(&self) -> u8 {
        if self.finishing_planes == 0 {
            0xFF
        } else {
            ((1u16 << self.num_bitplanes()) - 1) as u8
        }
    }

    /// Before BPLCON0 becomes `next`, keep any planes it drops in the shifters
    /// until their words run out. BPU chooses which planes are copied from the
    /// holding registers; it does not stop a word already copied.
    /// `tests/plane_drop.rs` has the evidence.
    pub fn finish_words_before(&mut self, next: u16) {
        let planes = self.num_bitplanes();
        let current = std::mem::replace(&mut self.bplcon0, next);
        if self.num_bitplanes() < planes && self.shift_count != 0 {
            self.finishing_planes = self.finishing_planes.max(planes as u8);
        }
        self.bplcon0 = current;
    }

    /// Write BPLCON0 on an 8362, whose serial clock leaves hires one colour
    /// clock after its output does.
    pub(crate) fn write_bplcon0_during_a_word(&mut self, value: u16) {
        self.finish_words_before(value);
        let was_hires = self.bplcon0 & 0x8000 != 0;
        self.write_bplcon0(value);
        if value & 0x8000 != 0 {
            self.hires_clock_ticks = 0;
        } else if was_hires {
            self.hires_clock_ticks = 2;
        }
    }

    /// Whether the serial clock is still at the hires rate under lores output.
    pub(crate) const fn hires_clock_lingers(&self) -> bool {
        self.hires_clock_ticks != 0
    }

    /// Count one output tick towards the serial clock leaving hires.
    pub(crate) fn advance_serial_clock_stage(&mut self) {
        self.hires_clock_ticks = self.hires_clock_ticks.saturating_sub(1);
    }

    /// The planes still finishing a word and the output ticks left at the hires
    /// clock, for a save to carry.
    #[must_use]
    pub const fn unfinished_word(&self) -> (u8, u8) {
        (self.finishing_planes, self.hires_clock_ticks)
    }

    /// Restore what [`Self::unfinished_word`] gave. `(0, 0)` suits a save made
    /// before the chip kept either.
    pub fn set_unfinished_word(&mut self, (planes, hires_ticks): (u8, u8)) {
        self.finishing_planes = planes.min(self.max_bitplanes);
        self.hires_clock_ticks = hires_ticks.min(2);
    }

    /// Create a new Denise in its power-on state.
    pub fn new() -> Self {
        Self {
            palette: [0; 32],
            palette_24: [0; 256],
            removed_raster: RemovedRaster,
            interlace_active: false,
            lof: true,
            fixed_hblank_active: false,
            max_bitplanes: 6,
            bpl_data: [0; 8],
            bpl_shift: [0; 8],
            shift_count: 0,
            bpl_shift_count: [0; 8],
            bpl_shift_32: [0; 8],
            bpl_shift_delay: [0; 8],
            bpl_prev_data: [0; 8],
            bpl_pending_data: [0; 8],
            bpl_pending_tail: [[0; 3]; 8],
            bpl_pending_tail_len: [0; 8],
            bpl_pending_copy_odd_planes: false,
            bpl_pending_copy_even_planes: false,
            bpl_scroll_pending_line: true,
            bplcon0: 0,
            bplcon1: 0,
            held_scroll: None,
            finishing_planes: 0,
            hires_clock_ticks: 0,
            bitplane_scroll_selector: 0,
            bplcon2: 0,
            bitplane_fmode: 0,
            bitplane_output_stage: [[(0, 0, 0, 0); 16]; 32],
            bitplane_output_cursor: 0,
            bitplane_serial_phase: 3,
            bitplane_serial_phase_even: 3,
            bitplane_serial_sample: (0, 0, 0, 0),
            bplcon4: 0x0011,
            clxcon: 0,
            clxcon2: 0,
            clxdat: 0,
            spr_pos: [0; 8],
            spr_last_shown: [(0, 0); 8],
            spr_shown_count: [0; 8],
            spr_pos_display: [0; 8],
            spr_pos_dirty: [false; 8],
            spr_ctl: [0; 8],
            spr_data: [0; 8],
            spr_datb: [0; 8],
            // Start armed for compatibility with existing direct-field tests.
            // Precise arm/disarm semantics are applied when register writes go
            // through the `write_sprite_*` helpers used by machine-amiga.
            spr_armed: [true; 8],
            spr_shift_data: [0; 8],
            spr_shift_datb: [0; 8],
            spr_shift_count: [0; 8],
            spr_width: 16,
            spr_current_code: [0; 8],
            spr_output_stage: [0; 8],
            spr_sample_hold: [0; 8],
            spr_sample_phase: [0; 8],
            spr_sample_delay: [0; 8],
            sprite_bpl1dat_enabled: false,
            spr_pixels_rendered: [0; 8],
            sprite_runtime_line_valid: false,
            sprite_runtime_beam_x: 0,
            sprite_runtime_beam_y: 0,
            last_shift_load_debug: DeniseShiftLoadDebug::default(),
            deferred_shift_load_after_source_pixels: None,
            ham_prev_rgb: 0,
            ham_prev_rgb24: 0,
            bpl_fifo: [[0; 4]; 8],
            bpl_fifo_len: [0; 8],
            bpl_fetch_tail: [[0; 3]; 8],
            bpl_fetch_tail_len: [0; 8],
        }
    }

    pub fn set_palette(&mut self, idx: usize, val: u16) {
        if idx < 32 {
            self.palette[idx] = val & 0x0FFF;
        }
    }

    /// CPU / copper write to a Denise-owned custom register.
    ///
    /// Unified dispatcher used by the live machine's custom-register
    /// bus and by Copper MOVEs. Handles the full Denise address slice:
    ///
    /// | Offset      | Register                                          |
    /// | ----------- | ------------------------------------------------- |
    /// | `$100`      | BPLCON0 (mirrored — Agnus owns the primary copy)  |
    /// | `$102`      | BPLCON1 (fine scroll, dual-playfield)             |
    /// | `$104`      | BPLCON2 (sprite/playfield priority)               |
    /// | `$098`      | CLXCON (collision match/enable mask)              |
    /// | `$10C`      | BPLCON4 (AGA-only; ignored here)                   |
    /// | `$110..$11C`| BPL1DAT..BPL6DAT (shift-load triggers on BPL1DAT) |
    /// | `$140..$17E`| SPRxPOS / SPRxCTL / SPRxDATA / SPRxDATB × 8       |
    /// | `$180..$1BE`| COLOR00..COLOR31                                  |
    ///
    /// Anything else is silently ignored; machine dispatch routes
    /// non-Denise registers elsewhere before reaching here.
    pub fn write_word(&mut self, offset: u16, val: u16) {
        match offset {
            0x098 => {
                self.clxcon = val;
                // WinUAE expand_clxcon and Minimig denise_collision.v:
                // a base-register write disables the AGA extension.
                self.clxcon2 = 0;
            }
            0x100 => self.write_bplcon0(val),
            0x102 => {
                self.bplcon1 = val;
                self.bitplane_scroll_selector = val;
            }
            0x104 => self.bplcon2 = val,
            0x110..=0x11C => {
                let plane = ((offset - 0x110) / 2) as usize;
                self.load_bitplane(plane, val);
                // BPL1DAT (plane 0) is always the last plane fetched
                // in each 8-CCK DMA group. Its arrival queues the
                // parallel shift-load that BPLCON1 will time via its
                // comparator.
                if plane == 0 {
                    self.queue_shift_load_from_bpl1dat();
                }
            }
            // 8 sprites × 8 register-bytes span $140..=$17F; the last is
            // SPR7DATB at $17E. The range must reach $17E or that write
            // is silently dropped and sprite 7 loses its B plane (#468).
            0x140..=0x17E => {
                let sprite = ((offset - 0x140) / 8) as usize;
                match (offset - 0x140) % 8 {
                    0 => self.write_sprite_pos(sprite, val),
                    2 => self.write_sprite_ctl(sprite, val),
                    4 => self.write_sprite_data(sprite, val),
                    6 => self.write_sprite_datb(sprite, val),
                    _ => {}
                }
            }
            0x180..=0x1BE => {
                let idx = ((offset - 0x180) / 2) as usize;
                self.set_palette(idx, val);
            }
            _ => {}
        }
    }

    pub(crate) fn write_bplcon0(&mut self, value: u16) {
        // Bit 6 is unused on the 8362. SHRES was added in Super Denise.
        self.bplcon0 = value & !0x0040;
    }

    /// Write BPLCON1 on an 8362: the copy comparators see it three output
    /// ticks later, as Lisa's do. `tests/midline_scroll.rs` has the evidence.
    pub(crate) fn write_bplcon1_through_output_stage(&mut self, value: u16) {
        // The custom bus can't write twice within three ticks.
        if self.held_scroll.is_none() && value != self.bplcon1 {
            self.held_scroll = Some((self.bplcon1, 3));
        }
        self.write_word(0x102, value);
    }

    /// Count one output tick towards a BPLCON1 write reaching the comparators.
    pub(crate) fn advance_held_scroll(&mut self) {
        self.held_scroll = match self.held_scroll {
            Some((scroll, ticks)) if ticks > 1 => Some((scroll, ticks - 1)),
            _ => None,
        };
    }

    /// The scroll still in use after a BPLCON1 write, and for how many more
    /// output ticks, for a save to carry.
    #[must_use]
    pub const fn held_scroll(&self) -> Option<(u16, u8)> {
        self.held_scroll
    }

    /// Restore what [`Self::held_scroll`] gave. `None` suits a save made
    /// before the stage existed: BPLCON1 then took effect at once.
    pub const fn set_held_scroll(&mut self, held: Option<(u16, u8)>) {
        self.held_scroll = held;
    }

    /// Convert 12-bit RGB (Amiga OCS) to 24-bit RGB (0x00RRGGBB).
    #[must_use]
    pub fn rgb12_to_rgb24(rgb12: u16) -> u32 {
        let r = ((rgb12 >> 8) & 0xF) as u32;
        let g = ((rgb12 >> 4) & 0xF) as u32;
        let b = (rgb12 & 0xF) as u32;
        ((r << 4 | r) << 16) | ((g << 4 | g) << 8) | (b << 4 | b)
    }

    /// Convert 24-bit RGB (0x00RRGGBB) to ARGB32 (0xFFRRGGBB).
    #[must_use]
    pub fn rgb24_to_argb32(rgb24: u32) -> u32 {
        0xFF000000 | rgb24
    }

    pub fn load_bitplane(&mut self, idx: usize, val: u16) {
        if idx < 8 {
            self.bpl_data[idx] = val;
            // A fresh transfer replaces the entire holding group. Its old
            // tail must not survive when parallel copy waits across a fetch.
            self.bpl_fetch_tail_len[idx] = 0;
        }
    }

    /// Stage a tail word from a wide (FMODE > 0) bitplane fetch.
    ///
    /// The words are held in `bpl_fetch_tail` until the group's first word
    /// commits to the shift register (`load_fifo_tail`), then moved into
    /// `bpl_fifo` to be popped as the shift register drains. Staging — not
    /// writing `bpl_fifo` directly — is what keeps the FIFO synced to the
    /// shift-load: the next group's fetch overlaps this group's display, so
    /// a direct write would corrupt the still-draining group. Only the
    /// 1..=3 words after word 0 are queued, so the cap is 3.
    pub fn push_bpl_fifo(&mut self, idx: usize, val: u16) {
        if idx < 8 {
            let len = self.bpl_fetch_tail_len[idx] as usize;
            if len < 3 {
                self.bpl_fetch_tail[idx][len] = val;
                self.bpl_fetch_tail_len[idx] += 1;
            }
        }
    }

    /// Move a plane's staged wide-fetch tail into the active FIFO, replacing
    /// any prior contents, and clear the staging. Called when the group's
    /// first word commits to the shift register so the FIFO holds exactly
    /// the tail of the group now being displayed. A no-op for 16-bit
    /// fetches (staging stays empty → FIFO cleared), keeping OCS / ECS
    /// byte-identical.
    fn load_fifo_tail(&mut self, plane: usize) {
        if plane >= 8 {
            return;
        }
        let len = self.bpl_fetch_tail_len[plane];
        for i in 0..len as usize {
            self.bpl_fifo[plane][i] = self.bpl_fetch_tail[plane][i];
        }
        self.bpl_fifo_len[plane] = len;
        self.bpl_fetch_tail_len[plane] = 0;
    }

    /// Pop one word from the AGA bitplane FIFO, if available.
    fn pop_bpl_fifo(&mut self, idx: usize) -> Option<u16> {
        if idx >= 8 || self.bpl_fifo_len[idx] == 0 {
            return None;
        }
        let val = self.bpl_fifo[idx][0];
        let len = self.bpl_fifo_len[idx] as usize;
        for i in 1..len {
            self.bpl_fifo[idx][i - 1] = self.bpl_fifo[idx][i];
        }
        self.bpl_fifo_len[idx] -= 1;
        Some(val)
    }

    pub fn read_clxdat(&mut self) -> u16 {
        let value = self.clxdat;
        self.clxdat = 0;
        value
    }

    /// Non-destructive CLXDAT read for the debug / inspection bus
    /// (`&self`). The real CPU read clears on read via [`Self::read_clxdat`];
    /// a `memory_read` of `$DFF00E` must not destroy collision state.
    #[must_use]
    pub fn peek_clxdat(&self) -> u16 {
        self.clxdat
    }

    pub fn write_sprite_pos(&mut self, sprite: usize, val: u16) {
        if sprite < 8 {
            // Register updates immediately for Agnus DMA control (vstart/vstop).
            self.spr_pos[sprite] = val;
            // Display comparator sees the new value one pixel later.
            self.spr_pos_dirty[sprite] = true;
        }
    }

    pub fn write_sprite_ctl(&mut self, sprite: usize, val: u16) {
        if sprite < 8 {
            self.spr_ctl[sprite] = val;
            // Writing SPRxCTL disables the horizontal comparator (HRM Fig. 4-13).
            self.spr_armed[sprite] = false;
            self.spr_shift_count[sprite] = 0;
            self.spr_current_code[sprite] = 0;
            self.note_sprite_shown(sprite);
        }
    }

    /// Remember the sprite's position and control words if they arm it.
    ///
    /// Called on the SPRxCTL write only: sprite DMA loads POS and then CTL,
    /// so a POS write on its own leaves a half-updated pair — the terminator's
    /// zero POS beside the old CTL — that would read as a sprite on line 256.
    fn note_sprite_shown(&mut self, sprite: usize) {
        let (pos, ctl) = (self.spr_pos[sprite], self.spr_ctl[sprite]);
        let vstart = (pos >> 8) | ((ctl & 0x0004) << 6);
        let vstop = (ctl >> 8) | ((ctl & 0x0002) << 7);
        // A pair starting above line $14 can never be displayed — sprite DMA
        // does not start until then — so it is a parked or dummy sprite.
        if vstart != vstop && vstart >= FIRST_SPRITE_DMA_LINE {
            self.spr_last_shown[sprite] = (pos, ctl);
            self.spr_shown_count[sprite] = self.spr_shown_count[sprite].wrapping_add(1);
        }
    }

    pub fn write_sprite_data(&mut self, sprite: usize, val: u16) {
        self.write_sprite_data_wide(sprite, u64::from(val));
    }

    /// Load the full `spr_width`-bit SPRxDATA value (the serial shifter
    /// payload). The 16-bit `write_sprite_data` is the CPU/copper path;
    /// AGA's wide-sprite DMA (FMODE 32/64 px) assembles 2/4 fetched words
    /// and loads them here (#99). Bits above `spr_width` are unused by the
    /// shifter.
    pub fn write_sprite_data_wide(&mut self, sprite: usize, val: u64) {
        if sprite < 8 {
            self.spr_data[sprite] = val;
            // Writing SPRxDATA arms the sprite comparator (manual mode) and is
            // also how DMA refreshes sprite line data before display.
            self.spr_armed[sprite] = true;
        }
    }

    pub fn write_sprite_datb(&mut self, sprite: usize, val: u16) {
        self.write_sprite_datb_wide(sprite, u64::from(val));
    }

    /// Load the full `spr_width`-bit SPRxDATB value. See
    /// [`Self::write_sprite_data_wide`] (#99).
    pub fn write_sprite_datb_wide(&mut self, sprite: usize, val: u64) {
        if sprite < 8 {
            self.spr_datb[sprite] = val;
        }
    }

    /// Cumulative count of composited pixels a sprite has contributed to
    /// the display. Non-zero means the sprite is actually drawing — a
    /// diagnostic/query surface (used to confirm DMA-driven sprites
    /// render). Returns 0 for out-of-range indices.
    #[must_use]
    pub fn sprite_pixels_rendered(&self, sprite: usize) -> u64 {
        self.spr_pixels_rendered.get(sprite).copied().unwrap_or(0)
    }

    /// Whether BPL1DAT has enabled sprite contribution on the current line.
    #[must_use]
    pub const fn sprite_bpl1dat_enabled(&self) -> bool {
        self.sprite_bpl1dat_enabled
    }

    /// Clock OCS's fixed blank comparators on one existing lores output tick.
    /// UAE compares the next counter with $0F/$5D. A strobe that skips an
    /// edge must retain the latch; its level cannot be derived from a range.
    pub fn advance_fixed_hblank(&mut self, counter: u16) {
        match counter.wrapping_add(1) & 511 {
            0x0F => self.fixed_hblank_active = true,
            0x5D => self.fixed_hblank_active = false,
            _ => {}
        }
    }

    /// Retained OCS blank level, after the most recent output comparison.
    #[must_use]
    pub const fn fixed_hblank_active(&self) -> bool {
        self.fixed_hblank_active
    }

    /// Reset per-line state for bitplane and sprite output timing.
    ///
    /// Clears `bpl_prev_data` so the BPLCON1 barrel-shift carry does not
    /// leak across scanlines, hides normal sprite contribution until the
    /// line's first BPL1DAT arrival, and sets `bpl_scroll_pending_line` for
    /// the legacy `trigger_shift_load()` path used by unit tests.
    pub fn begin_beam_line(&mut self) {
        self.finishing_planes = 0;
        self.bpl_scroll_pending_line = true;
        self.bpl_prev_data = [0; 8];
        self.bitplane_output_stage = [[(0, 0, 0, 0); 16]; 32];
        self.bitplane_output_cursor = 0;
        self.bitplane_serial_phase = 3;
        self.bitplane_serial_phase_even = 3;
        self.bitplane_serial_sample = (0, 0, 0, 0);
        self.sprite_bpl1dat_enabled = false;
        self.ham_prev_rgb = self.palette[0];
        self.ham_prev_rgb24 = self.palette_24[0];
        // Drop any wide-fetch words left over from the previous line so
        // they cannot leak into this one.
        self.bpl_fifo_len = [0; 8];
        self.bpl_fetch_tail_len = [0; 8];
    }

    #[must_use]
    pub fn last_shift_load_debug(&self) -> DeniseShiftLoadDebug {
        self.last_shift_load_debug
    }

    /// Capture every implemented register, bitplane and sprite pipeline field
    /// without advancing shifters, clearing collision latches or modifying
    /// framebuffer state.
    #[must_use]
    pub fn diagnostic_snapshot(&self) -> DeniseDiagnosticSnapshot {
        DeniseDiagnosticSnapshot {
            palette_12: self.palette,
            palette_24: self.palette_24,
            interlace_active: self.interlace_active,
            long_frame: self.lof,
            fixed_hblank_active: self.fixed_hblank_active,
            maximum_bitplanes: self.max_bitplanes,
            active_bitplanes: self.num_bitplanes(),
            bplcon0: self.bplcon0,
            bplcon1: self.bplcon1,
            bplcon2: self.bplcon2,
            bplcon4: self.bplcon4,
            clxcon: self.clxcon,
            clxcon2: self.clxcon2,
            clxdat: self.clxdat,
            bitplanes: DeniseBitplaneDiagnosticSnapshot {
                holding_data: self.bpl_data,
                bitplane_fmode: self.bitplane_fmode,
                serial_scroll_history: self.bitplane_output_stage,
                serial_scroll_cursor: self.bitplane_output_cursor,
                serial_clock_phase: self.bitplane_serial_phase,
                serial_clock_phase_even: self.bitplane_serial_phase_even,
                serial_held_sample: self.bitplane_serial_sample,
                shift_data: self.bpl_shift,
                shift_data_32: self.bpl_shift_32,
                aggregate_shift_count: self.shift_count,
                shift_counts: self.bpl_shift_count,
                shift_delays: self.bpl_shift_delay,
                previous_data: self.bpl_prev_data,
                pending_data: self.bpl_pending_data,
                pending_fetch_tails: self.bpl_pending_tail,
                pending_fetch_tail_lengths: self.bpl_pending_tail_len,
                pending_copy_odd_planes: self.bpl_pending_copy_odd_planes,
                pending_copy_even_planes: self.bpl_pending_copy_even_planes,
                scroll_pending_line: self.bpl_scroll_pending_line,
                active_fifo: self.bpl_fifo,
                active_fifo_lengths: self.bpl_fifo_len,
                staged_fetch_tails: self.bpl_fetch_tail,
                staged_fetch_tail_lengths: self.bpl_fetch_tail_len,
                deferred_shift_load_source_pixels: self.deferred_shift_load_after_source_pixels,
            },
            sprite_width: self.spr_width,
            sprites: std::array::from_fn(|sprite| DeniseSpriteDiagnosticSnapshot {
                position: self.spr_pos[sprite],
                display_position: self.spr_pos_display[sprite],
                position_dirty: self.spr_pos_dirty[sprite],
                control: self.spr_ctl[sprite],
                last_shown_position: self.spr_last_shown[sprite].0,
                last_shown_control: self.spr_last_shown[sprite].1,
                shown_count: self.spr_shown_count[sprite],
                data: self.spr_data[sprite],
                data_b: self.spr_datb[sprite],
                armed: self.spr_armed[sprite],
                shift_data: self.spr_shift_data[sprite],
                shift_data_b: self.spr_shift_datb[sprite],
                shift_count: self.spr_shift_count[sprite],
                current_code: self.spr_current_code[sprite],
                pending_output_code: if self.max_bitplanes == 8 {
                    self.spr_sample_delay[sprite] >> 6
                } else {
                    self.spr_output_stage[sprite]
                },
                lisa_sample_hold: self.spr_sample_hold[sprite],
                lisa_sample_phase: self.spr_sample_phase[sprite],
                lisa_sample_delay: self.spr_sample_delay[sprite],
                pixels_rendered: self.spr_pixels_rendered[sprite],
            }),
            sprite_bpl1dat_enabled: self.sprite_bpl1dat_enabled,
            sprite_runtime_line_valid: self.sprite_runtime_line_valid,
            sprite_runtime_beam_x: self.sprite_runtime_beam_x,
            sprite_runtime_beam_y: self.sprite_runtime_beam_y,
            ham_previous_rgb12: self.ham_prev_rgb,
            ham_previous_rgb24: self.ham_prev_rgb24,
            last_shift_load: self.last_shift_load_debug,
        }
    }

    /// Defer the next bitplane parallel shift-load until after `count`
    /// serialized source pixels have been consumed.
    ///
    /// This is a debug/bring-up hook for exploring sub-CCK load phase in hires
    /// modes without rewriting the caller's render pipeline ordering.
    pub fn defer_shift_load_after_source_pixels(&mut self, count: u8) {
        if count == 0 {
            self.trigger_shift_load();
        } else {
            self.deferred_shift_load_after_source_pixels = Some(count);
        }
    }

    /// Process a BPL1DAT arrival and queue its bitplane parallel load.
    ///
    /// Sprite contribution becomes eligible immediately. The separate copy
    /// into the bitplane serial shift registers happens later when Denise's
    /// horizontal comparator matches `BPLCON1`.
    /// The early BPL1DAT stage enables sprites independently of parallel copy.
    pub fn enable_sprites_from_bpl1dat(&mut self) {
        self.sprite_bpl1dat_enabled = true;
    }

    pub fn queue_shift_load_from_bpl1dat(&mut self) {
        self.enable_sprites_from_bpl1dat();
        self.bpl_pending_data = self.bpl_data;
        self.bpl_pending_tail = self.bpl_fetch_tail;
        self.bpl_pending_tail_len = self.bpl_fetch_tail_len;
        self.bpl_pending_copy_odd_planes = true;
        self.bpl_pending_copy_even_planes = true;
    }

    fn sprite_hstart(pos: u16, ctl: u16) -> u16 {
        ((pos & 0x00FF) << 1) | (ctl & 0x0001)
    }

    fn reset_sprite_line_runtime(&mut self, beam_y: u32) {
        self.spr_output_stage = [0; 8];
        self.spr_sample_hold = [0; 8];
        self.spr_sample_phase = [0; 8];
        self.spr_sample_delay = [0; 8];
        self.spr_shift_count = [0; 8];
        self.spr_current_code = [0; 8];
        // Latch current positions into the display shadow at line start.
        self.spr_pos_display = self.spr_pos;
        self.spr_pos_dirty = [false; 8];
        self.sprite_runtime_line_valid = true;
        self.sprite_runtime_beam_x = 0;
        self.sprite_runtime_beam_y = beam_y;
    }

    /// Whether Super Denise is drawing super-hires sprites, whose pixels last
    /// 70 ns instead of 140. OCS Denise never holds BPLCON0 bit 6, and Lisa
    /// has its own sprite clock.
    const fn superhires_sprites(&self) -> bool {
        self.max_bitplanes != 8 && self.bplcon0 & 0x0040 != 0
    }

    /// Take the next pixel out of a sprite's serial shifter.
    fn shift_sprite_code(&mut self, sprite: usize) -> u8 {
        if self.spr_shift_count[sprite] == 0 {
            return 0;
        }
        let msb = u32::from(self.spr_width) - 1;
        let lo = (self.spr_shift_data[sprite] >> msb) & 1;
        let hi = (self.spr_shift_datb[sprite] >> msb) & 1;
        self.spr_shift_data[sprite] <<= 1;
        self.spr_shift_datb[sprite] <<= 1;
        self.spr_shift_count[sprite] -= 1;
        (lo | (hi << 1)) as u8
    }

    fn step_sprite_runtime_one_pixel(&mut self, beam_x: u32) {
        // Propagate position writes with a 1-pixel pipeline delay:
        // the display comparator uses spr_pos_display which trails spr_pos.
        self.latch_moved_sprite_positions();

        // OCS sprites run at lores resolution: one sprite pixel per lores
        // pixel. `beam_x` is in lores units (one step per lores pixel, two
        // per colour clock), so the serial shifter advances on *every*
        // beam_x step. HSTART (SPRxPOS H8-H1 + SPRxCTL H0) is the lores
        // position the comparator matches against. An earlier model shifted
        // only once per two beam_x steps ("one pixel per CCK"), which made
        // every sprite pixel two lores pixels wide — invisible until the
        // first DMA-driven sprite (the Workbench pointer) rendered and
        // showed up double-width. gap #162.
        //
        // Super-hires on Super Denise is the exception. The A500+ photographs
        // of vAmigaTS `spralign` and `diwclip1` to `diwclip8` show sprites 0
        // to 3 at half the width, and sprites 4 to 7 not at all.
        let superhires = self.superhires_sprites();
        self.spr_current_code = [0; 8];
        if superhires {
            self.spr_output_stage = [0; 8];
        }
        for sprite in 0..8usize {
            if !self.spr_armed[sprite] || (superhires && sprite >= 4) {
                self.spr_shift_count[sprite] = 0;
                continue;
            }

            let pos = self.spr_pos_display[sprite];
            let ctl = self.spr_ctl[sprite];
            let hstart = u32::from(Self::sprite_hstart(pos, ctl));

            // Denise owns only the armed horizontal display comparator.
            // Agnus uses VSTART/VSTOP to decide when DMA supplies or
            // terminates line data. In manual mode one SPRxDATA write
            // repeats on every line until SPRxCTL disarms the sprite.
            let load_pulse = beam_x == hstart;

            // Load phase: copy sprite data regs into the serial shifters.
            // In this per-pixel sequencer the comparison loads the shifter
            // and composition observes its first MSB on the following lores
            // step. This realizes vAmiga's observed +2-hires-pixel placement
            // without biasing the HSTART register decode; pinned WinUAE
            // models the same one-lores-pixel start delay in its sprite
            // output latch.
            if load_pulse {
                self.spr_shift_data[sprite] = self.spr_data[sprite];
                self.spr_shift_datb[sprite] = self.spr_datb[sprite];
                self.spr_shift_count[sprite] = self.spr_width;
                continue;
            }

            if self.spr_shift_count[sprite] == 0 {
                // Shifter exhausted: emit nothing. No code clear is needed
                // here — `spr_current_code` was already zeroed for every
                // sprite at the top of this step (the `= [0; 8]` above), so an
                // exhausted sprite contributes no collision code for the rest
                // of the line. (This is why the "stale right-edge collision
                // trail" of issue #459 cannot occur; locked in by the
                // `exhausted_sprite_leaves_no_collision_trail*` regression.)
                continue;
            }

            // Output the current MSB, then advance one sprite pixel.
            if superhires {
                self.spr_output_stage[sprite] = self.shift_sprite_code(sprite);
            }
            self.spr_current_code[sprite] = self.shift_sprite_code(sprite);
        }
        // Retain the legacy snapshot history, without a second output tick.
        if self.max_bitplanes == 8 {
            self.spr_output_stage = self.spr_current_code;
        }
    }

    /// Advance Lisa at a 35 ns boundary. SPRES selects a serial bit every
    /// four, two or one samples, independent of the playfield clock.
    /// Move each rewritten SPRxPOS into the comparator's delayed copy.
    #[inline]
    fn latch_moved_sprite_positions(&mut self) {
        if self.spr_pos_dirty == [false; 8] {
            return;
        }
        for sprite in 0..8 {
            if self.spr_pos_dirty[sprite] {
                self.spr_pos_display[sprite] = self.spr_pos[sprite];
                self.spr_pos_dirty[sprite] = false;
            }
        }
    }

    fn step_lisa_sprite_sample(&mut self, beam_x: u32, sprite_sample_period: u8) {
        self.latch_moved_sprite_positions();
        for sprite in 0..8 {
            let ctl = self.spr_ctl[sprite];
            let hstart = u32::from(Self::sprite_hstart(self.spr_pos_display[sprite], ctl)) * 4
                + u32::from((ctl >> 4) & 1) * 2
                + u32::from((ctl >> 3) & 1);
            if !self.spr_armed[sprite] {
                self.spr_shift_count[sprite] = 0;
                self.spr_sample_hold[sprite] = 0;
            } else if beam_x == hstart {
                self.spr_shift_data[sprite] = self.spr_data[sprite];
                self.spr_shift_datb[sprite] = self.spr_datb[sprite];
                self.spr_shift_count[sprite] = self.spr_width;
                self.spr_sample_hold[sprite] = 0;
                self.spr_sample_phase[sprite] = 4;
            } else {
                self.spr_sample_phase[sprite] = self.spr_sample_phase[sprite].saturating_sub(1);
                if self.spr_sample_phase[sprite] == 0 {
                    self.spr_sample_hold[sprite] = 0;
                    if self.spr_shift_count[sprite] != 0 {
                        let msb = u32::from(self.spr_width) - 1;
                        self.spr_sample_hold[sprite] = (((self.spr_shift_data[sprite] >> msb) & 1)
                            | (((self.spr_shift_datb[sprite] >> msb) & 1) << 1))
                            as u8;
                        self.spr_shift_data[sprite] <<= 1;
                        self.spr_shift_datb[sprite] <<= 1;
                        self.spr_shift_count[sprite] -= 1;
                    }
                    self.spr_sample_phase[sprite] = sprite_sample_period;
                }
            }
            // Independent counter trace: HSTART + one lores load period.
            self.spr_current_code[sprite] = self.spr_sample_hold[sprite];
            self.spr_sample_delay[sprite] =
                (self.spr_sample_delay[sprite] << 2) | self.spr_sample_hold[sprite];
        }
    }

    /// [`Self::step_lisa_sprite_sample`] for all four samples of lores pixel
    /// `lores_x`, returning every sprite's code in each.
    ///
    /// The sprites do not affect each other, so each goes through its four
    /// samples in turn.
    fn step_lisa_sprite_tick(&mut self, lores_x: u32, sprite_sample_period: u8) -> [[u8; 8]; 4] {
        self.latch_moved_sprite_positions();
        let mut codes = [[0u8; 8]; 4];
        for sprite in 0..8 {
            if !self.spr_armed[sprite] {
                self.spr_shift_count[sprite] = 0;
                self.spr_sample_hold[sprite] = 0;
                self.spr_current_code[sprite] = 0;
                self.spr_sample_delay[sprite] = 0;
                continue;
            }
            let ctl = self.spr_ctl[sprite];
            let hstart = u32::from(Self::sprite_hstart(self.spr_pos_display[sprite], ctl)) * 4
                + u32::from((ctl >> 4) & 1) * 2
                + u32::from((ctl >> 3) & 1);
            let starts_at = hstart.wrapping_sub(lores_x * 4);
            let mut phase = self.spr_sample_phase[sprite];
            let mut hold = self.spr_sample_hold[sprite];
            if starts_at >= 4 && hold == 0 && self.spr_shift_count[sprite] == 0 {
                // Nothing to show: only the serial clock moves.
                if sprite_sample_period != 4 || phase == 0 {
                    for _ in 0..4 {
                        phase = phase.saturating_sub(1);
                        if phase == 0 {
                            phase = sprite_sample_period;
                        }
                    }
                    self.spr_sample_phase[sprite] = phase;
                }
                self.spr_current_code[sprite] = 0;
                self.spr_sample_delay[sprite] = 0;
                continue;
            }
            for (sample, codes) in codes.iter_mut().enumerate() {
                if starts_at == sample as u32 {
                    self.spr_shift_data[sprite] = self.spr_data[sprite];
                    self.spr_shift_datb[sprite] = self.spr_datb[sprite];
                    self.spr_shift_count[sprite] = self.spr_width;
                    hold = 0;
                    phase = 4;
                } else {
                    phase = phase.saturating_sub(1);
                    if phase == 0 {
                        hold = 0;
                        if self.spr_shift_count[sprite] != 0 {
                            let msb = u32::from(self.spr_width) - 1;
                            hold = (((self.spr_shift_data[sprite] >> msb) & 1)
                                | (((self.spr_shift_datb[sprite] >> msb) & 1) << 1))
                                as u8;
                            self.spr_shift_data[sprite] <<= 1;
                            self.spr_shift_datb[sprite] <<= 1;
                            self.spr_shift_count[sprite] -= 1;
                        }
                        phase = sprite_sample_period;
                    }
                }
                codes[sprite] = hold;
                self.spr_sample_delay[sprite] = (self.spr_sample_delay[sprite] << 2) | hold;
            }
            self.spr_sample_phase[sprite] = phase;
            self.spr_sample_hold[sprite] = hold;
            self.spr_current_code[sprite] = hold;
        }
        self.sprite_runtime_beam_x = lores_x * 4 + 3;
        codes
    }

    /// Take all four samples of lores pixel `lores_x` at once, if no sprite
    /// has anything to show, load or shift. Returns whether it did.
    fn pass_quiet_lisa_sprite_tick(&mut self, lores_x: u32, sprite_sample_period: u8) -> bool {
        if self.spr_sample_hold != [0; 8] || self.spr_shift_count != [0; 8] {
            return false;
        }
        self.latch_moved_sprite_positions();
        if self.spr_armed != [false; 8] {
            let mut loads = false;
            for sprite in 0..8 {
                let hstart =
                    Self::sprite_hstart(self.spr_pos_display[sprite], self.spr_ctl[sprite]);
                loads |= self.spr_armed[sprite] & (u32::from(hstart) == lores_x);
            }
            if loads {
                return false;
            }
            for sprite in 0..8 {
                let mut phase = self.spr_sample_phase[sprite];
                // Four steps of a four-sample period end where they began.
                if self.spr_armed[sprite] && (sprite_sample_period != 4 || phase == 0) {
                    for _ in 0..4 {
                        phase = phase.saturating_sub(1);
                        if phase == 0 {
                            phase = sprite_sample_period;
                        }
                    }
                    self.spr_sample_phase[sprite] = phase;
                }
            }
        }
        self.spr_current_code = [0; 8];
        // Two bits a sample: four clear samples empty the retained history.
        self.spr_sample_delay = [0; 8];
        self.sprite_runtime_beam_x = lores_x * 4 + 3;
        true
    }

    fn sync_lisa_sprite_sample(&mut self, beam_x: u32, beam_y: u32, sprite_sample_period: u8) {
        if !self.sprite_runtime_line_valid
            || self.sprite_runtime_beam_y != beam_y
            || beam_x <= self.sprite_runtime_beam_x
        {
            self.reset_sprite_line_runtime(beam_y);
            // Catch up a whole lores pixel at a time, then by samples.
            for lores_x in 0..beam_x / 4 {
                if !self.pass_quiet_lisa_sprite_tick(lores_x, sprite_sample_period) {
                    self.step_lisa_sprite_tick(lores_x, sprite_sample_period);
                }
            }
            for x in beam_x / 4 * 4..=beam_x {
                self.step_lisa_sprite_sample(x, sprite_sample_period);
            }
        } else {
            for x in self.sprite_runtime_beam_x + 1..=beam_x {
                self.step_lisa_sprite_sample(x, sprite_sample_period);
            }
        }
        self.sprite_runtime_beam_x = beam_x;
    }

    fn sync_sprite_runtime_to_beam(&mut self, beam_x: u32, beam_y: u32) {
        if !self.sprite_runtime_line_valid || self.sprite_runtime_beam_y != beam_y {
            self.reset_sprite_line_runtime(beam_y);
            // Fast-forward from the line start to the requested beam pixel.
            for x in 0..=beam_x {
                self.step_sprite_runtime_one_pixel(x);
            }
            self.sprite_runtime_beam_x = beam_x;
            return;
        }

        if beam_x <= self.sprite_runtime_beam_x {
            self.reset_sprite_line_runtime(beam_y);
            for x in 0..=beam_x {
                self.step_sprite_runtime_one_pixel(x);
            }
            self.sprite_runtime_beam_x = beam_x;
            return;
        }

        for x in (self.sprite_runtime_beam_x + 1)..=beam_x {
            self.step_sprite_runtime_one_pixel(x);
        }
        self.sprite_runtime_beam_x = beam_x;
    }

    fn sprite_pixel(&self, _beam_x: u32, _beam_y: u32) -> Option<SpritePixel> {
        // Minimal OCS sprite overlay:
        // - attached pairs (1->0, 3->2, 5->4, 7->6) produce 4-bit colors from
        //   the full sprite palette range (COLOR17..COLOR31, 0 => transparent)
        // - collision detection is handled separately from display priority
        // - lower sprite number wins on overlap (pair priority by lower sprite)
        for sprite in 0..8usize {
            if sprite & 1 == 1 {
                // Odd sprite is handled by the preceding even sprite when its
                // ATTACH bit is set.
                if (self.spr_ctl[sprite] & 0x0080) != 0 {
                    continue;
                }
            }

            let pair = sprite & !1;
            let odd = pair + 1;
            let odd_attached = odd < 8 && (self.spr_ctl[odd] & 0x0080) != 0;
            if sprite == pair && odd_attached {
                // Intentionally combine independently-evaluated odd/even sprite
                // codes at this beam position. This matches the HRM behavior
                // where attached pairs can move independently and, when
                // misaligned, pixels "revert" to shifted color subsets.
                let even_code = self.spr_current_code[pair];
                let odd_code = self.spr_current_code[odd];
                let code = ((odd_code as usize) << 2) | (even_code as usize);
                if code == 0 {
                    continue;
                }
                // Attached pair colour index = {OSPRM[3:0], odd[1:0],
                // even[1:0]} (Minimig `denise.v`): the OSPRM nibble
                // (BPLCON4 bits 3-0) supplies the high nibble, the 4 data
                // bits the low. Resets to 1 → the OCS $1x range.
                let osprm = (self.bplcon4 & 0x0F) as usize;
                let idx = (osprm << 4) | code;
                return Some(SpritePixel {
                    palette_idx: idx,
                    sprite_group: pair / 2,
                });
            }

            let code = self.spr_current_code[sprite];
            if code == 0 {
                continue;
            }
            // Non-attached colour index = {sprm[3:0], pair[1:0], code[1:0]}
            // (Minimig `denise.v`). The high nibble comes from BPLCON4 —
            // ESPRM (bits 7-4) for even sprites, OSPRM (bits 3-0) for odd —
            // and REPLACES the colour-table bank rather than XOR-ing a
            // fixed base. BPLCON4 resets to $0011, so the default high
            // nibble is 1 (the OCS COLOR17.. range); AGA software repoints
            // each pair into any 16-colour block of the 256-entry table.
            let sprm = if sprite & 1 == 1 {
                (self.bplcon4 & 0x0F) as usize // OSPRM — odd sprites
            } else {
                ((self.bplcon4 >> 4) & 0x0F) as usize // ESPRM — even sprites
            };
            let idx = (sprm << 4) | ((sprite / 2) << 2) | usize::from(code);
            return Some(SpritePixel {
                palette_idx: idx,
                sprite_group: sprite / 2,
            });
        }
        None
    }

    fn collision_group_mask(&self, _beam_x: u32, _beam_y: u32) -> u8 {
        let mut mask = 0u8;
        for sprite in 0..8usize {
            let code = self.spr_current_code[sprite];
            if code == 0 {
                continue;
            }
            let group = sprite / 2;
            if (sprite & 1) == 0 || self.clxcon_odd_sprite_enabled(sprite) {
                mask |= 1u8 << group;
            }
        }
        mask
    }

    fn clxcon_odd_sprite_enabled(&self, sprite: usize) -> bool {
        match sprite {
            1 => (self.clxcon & 0x1000) != 0, // ENSP1
            3 => (self.clxcon & 0x2000) != 0, // ENSP3
            5 => (self.clxcon & 0x4000) != 0, // ENSP5
            7 => (self.clxcon & 0x8000) != 0, // ENSP7
            _ => true,
        }
    }

    fn clxcon_bitplane_match(&self, plane_bits_mask: u8, even_planes: bool) -> bool {
        self.clxcon_planes_match(plane_bits_mask, if even_planes { 0xAA } else { 0x55 })
    }

    /// Whether every enabled plane in `group_mask` has its CLXCON value.
    #[inline]
    fn clxcon_planes_match(&self, plane_bits_mask: u8, group_mask: u8) -> bool {
        // CLXCON bit layout:
        //   ENBP1..ENBP6 = bits 6..11
        //   MVBP1..MVBP6 = bits 0..5
        //
        // Plane numbering is 1-based in the docs, while `plane_bits_mask`
        // stores bitplane 1 in bit 0, bitplane 6 in bit 5.
        let enabled_planes = ((self.clxcon >> 6) & 0x3F) as u8
            | if self.max_bitplanes == 8 {
                (self.clxcon2 & 0xC0) as u8
            } else {
                0
            };
        let expected_planes = (self.clxcon & 0x3F) as u8
            | if self.max_bitplanes == 8 {
                ((self.clxcon2 & 3) << 6) as u8
            } else {
                0
            };
        (plane_bits_mask ^ expected_planes) & enabled_planes & group_mask == 0
    }

    /// Latch the collisions of one sample.
    ///
    /// The playfields collide only inside the display window, on a line that
    /// has had bitplane data. vAmigaTS `sprcollbrd1` and `sprcollbrd2` set
    /// CLXCON to ask for clear planes, which only the border and the lines
    /// with the bitplanes off could supply. Photographs of an A500, A500+ and
    /// A1200 show CLXDAT bit 0 clear.
    ///
    /// A plane BPLCON0 has dropped compares as clear while its last word is
    /// still on screen. An A500 photograph of `sprcoll8` has both the whole
    /// word and CLXDAT bit 0 set, which here only the dropped plane can supply.
    /// No photograph shows that this is the chip's reason.
    fn latch_collisions(&mut self, window_open: bool, plane_bits_mask: u8, sprite_groups: u8) {
        let plane_bits_mask = if window_open {
            plane_bits_mask & self.planes_compared()
        } else {
            0
        };
        let playfield_shown = window_open && self.sprite_bpl1dat_enabled;
        if sprite_groups == 0 {
            // Without a sprite only the playfield-to-playfield bit can be
            // set, and it needs both plane groups to match.
            self.clxdat |=
                u16::from(playfield_shown && self.clxcon_planes_match(plane_bits_mask, 0xFF));
            return;
        }
        let even_bitplanes_match = self.clxcon_bitplane_match(plane_bits_mask, true);
        // Single playfield: the odd sprite-collision group requires a match
        // across all enabled planes. DBLPF exposes independent comparisons.
        // WinUAE denise_collide_sprites; Minimig denise_collision.v oddmatch.
        let odd_bitplanes_match = self.clxcon_bitplane_match(plane_bits_mask, false)
            && (self.bplcon0 & 0x0400 != 0 || even_bitplanes_match);
        let mut bits = 0u16;
        if playfield_shown && odd_bitplanes_match && even_bitplanes_match {
            bits |= 1 << 0;
        }

        for group in 0..4u8 {
            if (sprite_groups & (1u8 << group)) == 0 {
                continue;
            }
            if odd_bitplanes_match {
                bits |= 1u16 << (1 + group);
            }
            if even_bitplanes_match {
                bits |= 1u16 << (5 + group);
            }
        }

        // Sprite pair-group collisions: SP01/SP23/SP45/SP67
        if (sprite_groups & 0b0011) == 0b0011 {
            bits |= 1 << 9;
        }
        if (sprite_groups & 0b0101) == 0b0101 {
            bits |= 1 << 10;
        }
        if (sprite_groups & 0b1001) == 0b1001 {
            bits |= 1 << 11;
        }
        if (sprite_groups & 0b0110) == 0b0110 {
            bits |= 1 << 12;
        }
        if (sprite_groups & 0b1010) == 0b1010 {
            bits |= 1 << 13;
        }
        if (sprite_groups & 0b1100) == 0b1100 {
            bits |= 1 << 14;
        }

        self.clxdat |= bits;
    }

    fn compose_playfield_pixel(
        &self,
        raw_color_idx: usize,
        pf1_code: u8,
        pf2_code: u8,
        pf2_palette_offset: u8,
    ) -> PlayfieldPixel {
        let dual_playfield = (self.bplcon0 & 0x0400) != 0; // DBLPF
        let mut pf = if !dual_playfield {
            // A single playfield takes its place among the sprites from
            // PF2P, not PF1P: "PF2P2 - PF2P0, bits 5-3, are the priority
            // bits for normal (non-dual) playfields" (Amiga Hardware
            // Reference Manual, 1989, Table 7-1 note; emu198x/emu198x#2501).
            PlayfieldPixel {
                visible_color_idx: raw_color_idx,
                front_playfield: if raw_color_idx != 0 {
                    Some(PlayfieldId::Pf2)
                } else {
                    None
                },
            }
        } else {
            let pf1_nonzero = pf1_code != 0;
            let pf2_nonzero = pf2_code != 0;
            match (pf1_nonzero, pf2_nonzero) {
                (false, false) => PlayfieldPixel {
                    visible_color_idx: 0,
                    front_playfield: None,
                },
                (true, false) => PlayfieldPixel {
                    visible_color_idx: usize::from(pf1_code),
                    front_playfield: Some(PlayfieldId::Pf1),
                },
                (false, true) => PlayfieldPixel {
                    visible_color_idx: usize::from(pf2_palette_offset) + usize::from(pf2_code),
                    front_playfield: Some(PlayfieldId::Pf2),
                },
                (true, true) => {
                    let pf2_front = (self.bplcon2 & 0x0040) != 0; // PF2PRI
                    if pf2_front {
                        PlayfieldPixel {
                            visible_color_idx: usize::from(pf2_palette_offset)
                                + usize::from(pf2_code),
                            front_playfield: Some(PlayfieldId::Pf2),
                        }
                    } else {
                        PlayfieldPixel {
                            visible_color_idx: usize::from(pf1_code),
                            front_playfield: Some(PlayfieldId::Pf1),
                        }
                    }
                }
            }
        };

        // HAM still decodes in dual playfield (emu198x/emu198x#2503). The
        // control bits come from raw planes 5 and 6; the four-bit value, for
        // a plain lookup and for a modify alike, is the dual-playfield index.
        // vAmigaTS block3 (BPLCON0 HAM|DPF, BPU 5-7, known plane data and
        // palette) fixes this pixel by pixel, and the A500 photos of block3
        // and dualpf1 show it. The Lisa logic, an AGA chip, shows the HAM
        // enable has no DBLPF input (prio sheet). OCS and ECS only: AGA
        // composes through this function too but decodes HAM in its own
        // resolver, and no A1200 evidence has been read for this case yet.
        let ham = (self.bplcon0 & 0x0800) != 0;
        let ham_active = ham && self.num_bitplanes() >= 5;

        // Priority codes 5-7 are invalid (HRM Table 7-2 lists 0-4) and
        // remove playfield pixels (emu198x/emu198x#2502). A single playfield
        // with PF2P above 4 drops planes 1-4 wherever plane 5 is set. In dual
        // playfield, a playfield whose code is above 4 draws colour 0 where
        // it is in front, still covering the playfield behind it. No manual
        // describes this; the vAmigaTS A500 photos show it (invprio0,
        // invprio3, sprites5, dualpf9), and the umbrella's
        // 2026-vamigats-hardware-observations.md records them. A single
        // playfield in HAM keeps its pixels; in HAM with dual playfield the
        // invalid playfield's index still drops to 0 and HAM modifies from
        // there (invprio3). OCS and ECS only: no A1200 evidence has been read.
        if self.max_bitplanes <= 6 {
            let pf1p = self.bplcon2 & 0x0007;
            let pf2p = (self.bplcon2 >> 3) & 0x0007;
            if !dual_playfield {
                if !ham_active && pf2p > 4 && raw_color_idx & 0x10 != 0 {
                    pf.visible_color_idx = raw_color_idx & 0x30;
                }
            } else {
                let invalid = match pf.front_playfield {
                    Some(PlayfieldId::Pf1) => pf1p > 4,
                    Some(PlayfieldId::Pf2) => pf2p > 4,
                    None => false,
                };
                if invalid {
                    pf.visible_color_idx = 0;
                }
            }
        }

        if self.max_bitplanes <= 6 && dual_playfield && ham_active {
            let control = raw_color_idx & 0x30;
            pf.visible_color_idx = control | (pf.visible_color_idx & 0x0F);
        }

        // BPLCON4 BPLAM (bits 15-8): XOR the playfield colour index just
        // before the palette lookup, matching WinUAE
        // (`pix ^ bplcon4_denise_xor_val`). AGA-only — BPLAM is 0 in the
        // BPLCON4 reset value ($0011, whose set bits are the sprite ESPRM/
        // OSPRM nibbles), so this is a no-op on OCS/ECS. It affects the
        // *colour* only: playfield priority (`front_playfield`) and
        // collision both key off the raw plane bits, not this index (#96).
        pf.visible_color_idx ^= ((self.bplcon4 >> 8) & 0xFF) as usize;
        pf
    }

    /// Copy all bitplane holding latches into the shift registers.
    /// On real hardware this happens when BPL1DAT (plane 0) is written,
    /// which is always the last plane fetched in each 8-CCK DMA group.
    pub fn trigger_shift_load(&mut self) {
        self.restart_lisa_serial_clock();
        self.deferred_shift_load_after_source_pixels = None;
        self.bpl_pending_copy_odd_planes = false;
        self.bpl_pending_copy_even_planes = false;

        // BPLCON1 fine-scroll is a continuous barrel shift across fetched
        // bitplane words. Model this by combining the previous and current
        // DMA words per plane when loading the serial shift registers.
        let hires = (self.bplcon0 & 0x8000) != 0;
        // PF1H (low nibble) delays odd-numbered planes; PF2H delays even.
        // Delays use lores clocks: hires masks to seven clocks, then shifts
        // two serial pixels per clock. See WinUAE update_bplcon1().
        let (odd_delay, even_delay, _) = self.bplcon1_scrolls_for_current_mode();
        // The immediate-load helper bypasses the physical copy comparator;
        // Lisa must not also barrel-shift the freshly loaded word.
        let odd_scroll = if self.max_bitplanes == 8 {
            0
        } else {
            odd_delay << u8::from(hires)
        };
        let even_scroll = if self.max_bitplanes == 8 {
            0
        } else {
            even_delay << u8::from(hires)
        };
        self.bpl_scroll_pending_line = false;
        let num_bpl = self.num_bitplanes();
        let mut shift_dbg = DeniseShiftLoadDebug {
            hires,
            odd_scroll,
            even_scroll,
            num_bitplanes: num_bpl as u8,
            planes: [DeniseShiftLoadPlaneDebug::default(); 3],
        };
        for i in 0..8 {
            if i >= num_bpl {
                self.bpl_shift[i] = 0;
                self.bpl_shift_count[i] = 0;
                self.bpl_shift_delay[i] = 0;
                self.bpl_prev_data[i] = 0;
                continue;
            }
            let raw = self.bpl_data[i];
            let prev = self.bpl_prev_data[i];
            let scroll = if i & 1 == 0 { odd_scroll } else { even_scroll };
            let combined = (u32::from(prev) << 16) | u32::from(raw);
            self.bpl_shift[i] = if scroll == 0 {
                raw
            } else {
                (combined >> scroll) as u16
            };
            if i < 3 {
                shift_dbg.planes[i] = DeniseShiftLoadPlaneDebug {
                    raw,
                    prev,
                    scroll,
                    combined_hi: (combined >> 16) as u16,
                    combined_lo: combined as u16,
                    shift_loaded: self.bpl_shift[i],
                };
            }
            self.bpl_shift_count[i] = 16;
            self.bpl_shift_delay[i] = 0;
            self.bpl_prev_data[i] = raw;
            self.load_lisa_32_shift(i, raw);
            // Hand this group's wide-fetch tail to the FIFO in lockstep
            // with the word-0 load (no-op for 16-bit fetches).
            self.load_fifo_tail(i);
        }
        self.last_shift_load_debug = shift_dbg;
        self.shift_count = 16;
    }

    fn bitplane_scroll_mask(&self) -> u8 {
        let fetch_mask = if self.max_bitplanes == 8 {
            match self.bitplane_fmode & 3 {
                0 => 15,
                1 | 2 => 31,
                _ => 63,
            }
        } else {
            15
        };
        // Super-hires shifts a word out in four lores pixels on Super Denise
        // as on Lisa, so the comparator has to match every four. Only those
        // chips hold bit 6: `write_bplcon0` drops it on the 8362.
        let resolution = if self.bplcon0 & 0x0040 != 0 {
            2
        } else {
            u8::from(self.bplcon0 & 0x8000 != 0 || self.hires_clock_lingers())
        };
        fetch_mask >> resolution
    }

    fn bplcon1_scrolls_for_current_mode(&self) -> (u8, u8, bool) {
        let bplcon1 = if self.max_bitplanes == 8 {
            self.bitplane_scroll_selector
        } else {
            self.held_scroll.map_or(self.bplcon1, |(scroll, _)| scroll)
        };
        let hires = (self.bplcon0 & 0x8000) != 0;
        let mask = self.bitplane_scroll_mask();
        let extended = self.max_bitplanes == 8;
        let odd_scroll =
            ((bplcon1 & 15) | if extended { (bplcon1 & 0x0C00) >> 6 } else { 0 }) as u8 & mask;
        let even_scroll = (((bplcon1 >> 4) & 15)
            | if extended {
                (bplcon1 & 0xC000) >> 10
            } else {
                0
            }) as u8
            & mask;
        (odd_scroll, even_scroll, hires)
    }

    fn commit_pending_shift_load_group(&mut self, odd_planes: bool) {
        self.restart_lisa_serial_group(odd_planes);
        let num_bpl = self.num_bitplanes();
        if self.max_bitplanes == 8 && self.shifting_planes() > num_bpl {
            self.hold_lisa_planes_through_copy(num_bpl, odd_planes);
        }
        for plane in 0..num_bpl {
            let plane_is_odd_numbered = plane % 2 == 0; // plane 0 => BPL1
            if plane_is_odd_numbered != odd_planes {
                continue;
            }
            let holding = self.bpl_pending_data[plane];
            self.bpl_shift[plane] = holding;
            self.bpl_shift_count[plane] = 16;
            self.bpl_shift_delay[plane] = 0;
            if self.max_bitplanes == 8 {
                // BPL1DAT captures the complete holding group, including
                // every wide-fetch tail. Later DMA writes cannot change it
                // while this group's comparator waits.
                let len = self.bpl_pending_tail_len[plane];
                if self.bitplane_fmode & 3 != 3 {
                    self.bpl_shift_32[plane] = if len == 0 {
                        u32::from(holding)
                    } else {
                        (u32::from(holding) << 16) | u32::from(self.bpl_pending_tail[plane][0])
                    };
                }
                self.bpl_fifo[plane][..usize::from(len)]
                    .copy_from_slice(&self.bpl_pending_tail[plane][..usize::from(len)]);
                self.bpl_fifo_len[plane] = len;
            } else {
                self.load_fifo_tail(plane);
            }
        }
    }

    /// Lisa's copy strobe takes the place of a shift in every plane, so a plane
    /// it does not copy shows its last bit for one more pixel.
    fn hold_lisa_planes_through_copy(&mut self, first: usize, odd_planes: bool) {
        for plane in first..self.shifting_planes() {
            if (plane % 2 == 0) != odd_planes || !(1..16).contains(&self.bpl_shift_count[plane]) {
                continue;
            }
            // The restarted serial clock shifts at once. Put the bit back.
            let bit = self.bitplane_serial_sample.3 >> plane & 1;
            self.bpl_shift[plane] = self.bpl_shift[plane] >> 1 | u16::from(bit) << 15;
            let tap = if self.bitplane_fmode & 3 == 0 { 15 } else { 31 };
            let below = self.bpl_shift_32[plane] >> 1 & ((1 << tap) - 1);
            self.bpl_shift_32[plane] = below | u32::from(bit) << tap;
            self.bpl_shift_count[plane] += 1;
        }
    }

    fn restart_lisa_serial_clock(&mut self) {
        self.restart_lisa_serial_group(true);
        self.restart_lisa_serial_group(false);
    }

    fn restart_lisa_serial_group(&mut self, odd_planes: bool) {
        let source_samples = if self.bplcon0 & 0x40 != 0 {
            4
        } else if self.bplcon0 & 0x8000 != 0 {
            2
        } else {
            1
        };
        if odd_planes {
            self.bitplane_serial_phase = 4 - source_samples;
        } else {
            self.bitplane_serial_phase_even = 4 - source_samples;
        }
    }

    fn load_lisa_32_shift(&mut self, plane: usize, head: u16) {
        if self.max_bitplanes == 8 && self.bitplane_fmode & 3 != 3 {
            self.bpl_shift_32[plane] = if self.bpl_fetch_tail_len[plane] == 0 {
                u32::from(head)
            } else {
                (u32::from(head) << 16) | u32::from(self.bpl_fetch_tail[plane][0])
            };
        }
    }

    fn update_shift_count_from_planes(&mut self) {
        self.shift_count = self
            .bpl_shift_count
            .iter()
            .zip(self.bpl_shift_delay.iter())
            .map(|(&count, &delay)| count.saturating_add(delay))
            .max()
            .unwrap_or(0);
    }

    /// Whether a waiting load can be copied during this lores pixel.
    fn lisa_shift_load_may_be_due(&mut self, comparator_phase: u16) -> bool {
        if !self.bpl_pending_copy_odd_planes && !self.bpl_pending_copy_even_planes {
            return false;
        }
        let (odd_scroll, even_scroll, _) = self.bplcon1_scrolls_for_current_mode();
        let phase = comparator_phase as u8 & self.bitplane_scroll_mask();
        let may_be_due = phase == odd_scroll || phase == even_scroll;
        if !may_be_due {
            self.update_shift_count_from_planes();
        }
        may_be_due
    }

    fn apply_pending_shift_load_if_due(&mut self, phase_counter: u16) {
        if !self.bpl_pending_copy_odd_planes && !self.bpl_pending_copy_even_planes {
            return;
        }
        let (odd_scroll, even_scroll, hires) = self.bplcon1_scrolls_for_current_mode();
        let phase_mask = self.bitplane_scroll_mask();
        let lisa = self.max_bitplanes == 8;
        let phase = (if lisa {
            phase_counter >> 2
        } else {
            phase_counter
        } as u8)
            & phase_mask;
        let copy_due = |scroll: u8, fractional_shift: u8| {
            if lisa {
                let resolution = if self.bplcon0 & 0x40 != 0 {
                    2
                } else if hires {
                    1
                } else {
                    0
                };
                let quantize = 2 - resolution;
                let fractional = ((self.bitplane_scroll_selector >> fractional_shift) & 3)
                    >> quantize
                    << quantize;
                phase_counter & (u16::from(phase_mask) * 4 + 3)
                    == u16::from(scroll) * 4 + fractional
            } else {
                phase == scroll
            }
        };
        let odd_due = copy_due(odd_scroll, 8);
        let even_due = copy_due(even_scroll, 12);
        if self.bpl_pending_copy_odd_planes && odd_due {
            self.commit_pending_shift_load_group(true);
            self.bpl_pending_copy_odd_planes = false;
        }
        if self.bpl_pending_copy_even_planes && even_due {
            self.commit_pending_shift_load_group(false);
            self.bpl_pending_copy_even_planes = false;
        }

        // Keep legacy debug payload populated with a snapshot of the raw latches
        // when a pending load commits.
        if (!self.bpl_pending_copy_odd_planes || phase == odd_scroll)
            && (!self.bpl_pending_copy_even_planes || phase == even_scroll)
        {
            let num_bpl = self.num_bitplanes();
            let mut dbg = DeniseShiftLoadDebug {
                hires,
                odd_scroll,
                even_scroll,
                num_bitplanes: num_bpl as u8,
                planes: [DeniseShiftLoadPlaneDebug::default(); 3],
            };
            for i in 0..num_bpl.min(3) {
                dbg.planes[i] = DeniseShiftLoadPlaneDebug {
                    raw: self.bpl_pending_data[i],
                    prev: self.bpl_prev_data[i],
                    scroll: if i & 1 == 0 { odd_scroll } else { even_scroll },
                    combined_hi: self.bpl_prev_data[i],
                    combined_lo: self.bpl_pending_data[i],
                    shift_loaded: self.bpl_shift[i],
                };
            }
            self.last_shift_load_debug = dbg;
        }

        self.update_shift_count_from_planes();
    }

    pub fn rgb12_to_argb32(rgb12: u16) -> u32 {
        let r = ((rgb12 >> 8) & 0xF) as u8;
        let g = ((rgb12 >> 4) & 0xF) as u8;
        let b = (rgb12 & 0xF) as u8;
        let r8 = (r << 4) | r;
        let g8 = (g << 4) | g;
        let b8 = (b << 4) | b;
        0xFF000000 | (u32::from(r8) << 16) | (u32::from(g8) << 8) | u32::from(b8)
    }

    /// Resolve a playfield colour index to 12-bit RGB, accounting for the
    /// current display mode (normal, EHB, or HAM).
    ///
    /// - **Normal** (≤5 planes, or DBLPF): index 0-31 → palette lookup.
    /// - **EHB** (6 planes, no HAM, no DBLPF): index 0-31 from palette;
    ///   index 32-63 halves the RGB of the base colour (index & 31).
    /// - **HAM** (HOMOD set, 6 planes, no DBLPF): bits 5-4 select mode:
    ///   00 = palette[bits 3-0], 01 = modify blue, 10 = modify red,
    ///   11 = modify green of the previous pixel's colour.
    ///
    /// Updates `ham_prev_rgb` for HAM mode continuity across pixels.
    pub fn resolve_color_rgb12(&mut self, color_idx: u8) -> u16 {
        let ham = (self.bplcon0 & 0x0800) != 0;
        let dual_playfield = (self.bplcon0 & 0x0400) != 0;
        let num_planes = self.num_bitplanes();

        if ham && num_planes >= 5 {
            // HAM mode: 6-bit value, top 2 bits = control. In dual
            // playfield, compose_playfield_pixel has already put the
            // dual-playfield index in the low bits for a plain lookup.
            let control = (color_idx >> 4) & 0x03;
            let data = u16::from(color_idx & 0x0F);
            let rgb = match control {
                0b00 => self.palette[data as usize],
                0b01 => (self.ham_prev_rgb & 0xFF0) | data, // Modify blue
                0b10 => (self.ham_prev_rgb & 0x0FF) | (data << 8), // Modify red
                0b11 => (self.ham_prev_rgb & 0xF0F) | (data << 4), // Modify green
                _ => unreachable!(),
            };
            self.ham_prev_rgb = rgb;
            rgb
        } else if !ham && !dual_playfield && num_planes == 6 {
            // EHB mode: 6-bit index, bit 5 = half-brite flag
            let base_idx = (color_idx & 0x1F) as usize;
            if color_idx & 0x20 != 0 {
                // Half-brite: halve each RGB nibble
                let base = self.palette[base_idx];
                let r = ((base >> 8) & 0xF) >> 1;
                let g = ((base >> 4) & 0xF) >> 1;
                let b = (base & 0xF) >> 1;
                (r << 8) | (g << 4) | b
            } else {
                self.palette[base_idx]
            }
        } else {
            // Normal mode: direct palette lookup
            self.palette[(color_idx as usize) & 0x1F]
        }
    }

    fn ensure_legacy_shift_state_compat(&mut self) {
        // Older unit tests directly set `shift_count`/`bpl_shift` without using
        // `trigger_shift_load()`. Lazily mirror that into the per-plane state.
        if self.shift_count == 0 {
            return;
        }
        if self.bpl_shift_count != [0; 8] || self.bpl_shift_delay != [0; 8] {
            return;
        }
        self.bpl_shift_count = [self.shift_count; 8];
        if self.max_bitplanes == 8 {
            self.bpl_shift_32 = self.bpl_shift.map(u32::from);
        }
    }

    fn shift_one_playfield_source_pixel(&mut self) -> (usize, u8, u8, u8) {
        self.shift_playfield_group_source_pixel(0xFF)
    }

    /// Shift the planes in `planes` together, when no plane is delayed.
    ///
    /// Gives the same result as the plane-by-plane path below, without a
    /// branch for each plane.
    fn shift_undelayed_planes(&mut self, planes: u8) -> (usize, u8, u8, u8) {
        let lisa_32 = self.max_bitplanes == 8 && self.bitplane_fmode & 3 != 3;
        if self.shift_count == 0 && !lisa_32 {
            return (0, 0, 0, 0);
        }
        if self.shift_registers_empty() {
            // Every register is empty, so shifting changes nothing.
            self.shift_count = 0;
            return (0, 0, 0, 0);
        }
        let shown = planes & ((1u16 << self.shifting_planes()) - 1) as u8;
        // One for each plane that shifts now. A 16-bit register that has run
        // out stops; Lisa's 32-bit register keeps shifting.
        let mut step = [0u8; 8];
        for (plane, step) in step.iter_mut().enumerate() {
            *step = (shown >> plane) & 1 & u8::from(lisa_32 || self.bpl_shift_count[plane] != 0);
        }
        let mut bits = 0u8;
        if lisa_32 {
            let tap = if self.bitplane_fmode & 3 == 0 { 15 } else { 31 };
            for (plane, &step) in step.iter().enumerate() {
                bits |= ((self.bpl_shift_32[plane] >> tap) as u8 & step) << plane;
                self.bpl_shift_32[plane] <<= step;
            }
        } else {
            for (plane, &step) in step.iter().enumerate() {
                bits |= ((self.bpl_shift[plane] >> 15) as u8 & step) << plane;
            }
        }
        for (plane, &step) in step.iter().enumerate() {
            self.bpl_shift[plane] <<= step;
            self.bpl_shift_count[plane] = self.bpl_shift_count[plane].saturating_sub(step);
        }
        if self.bpl_fifo_len != [0; 8] {
            for (plane, &step) in step.iter().enumerate() {
                if step != 0
                    && self.bpl_shift_count[plane] == 0
                    && let Some(word) = self.pop_bpl_fifo(plane)
                {
                    self.bpl_shift[plane] = word;
                    self.bpl_shift_count[plane] = 16;
                }
            }
        }
        self.shift_count = self.bpl_shift_count.iter().copied().max().unwrap_or(0);
        (
            usize::from(bits),
            Self::playfield_code(bits),
            Self::playfield_code(bits >> 1),
            bits,
        )
    }

    /// Whether every shift register holds clear bits and nothing is queued.
    #[inline]
    fn shift_registers_empty(&self) -> bool {
        self.bpl_shift_count == [0; 8]
            && self.bpl_shift == [0; 8]
            && self.bpl_shift_32 == [0; 8]
            && self.bpl_fifo_len == [0; 8]
    }

    /// Whether this tick can only produce background: Lisa has no bitplane
    /// data in flight and the last serial sample was clear.
    #[inline]
    fn lisa_playfield_is_clear(&self) -> bool {
        self.shift_count == 0
            && self.bplcon0 != 0
            && !self.bpl_pending_copy_odd_planes
            && !self.bpl_pending_copy_even_planes
            && self.bitplane_serial_sample == (0, 0, 0, 0)
            && self.bpl_shift_delay == [0; 8]
            && self.deferred_shift_load_after_source_pixels.is_none()
            && self.shift_registers_empty()
    }

    /// Advance the serial clocks and retained history over four clear
    /// samples, latching the collisions that clear bitplanes can cause if the
    /// window is open for any of them.
    fn pass_clear_lisa_playfield_tick(&mut self, source_pixels: u8, window_open: bool) {
        for phase in [
            &mut self.bitplane_serial_phase,
            &mut self.bitplane_serial_phase_even,
        ] {
            for _ in 0..4 {
                *phase += source_pixels;
                if *phase >= 4 {
                    *phase = 0;
                }
            }
        }
        for _ in 0..4 {
            let cursor = usize::from(self.bitplane_output_cursor);
            self.bitplane_output_stage[cursor / 16][cursor % 16] = (0, 0, 0, 0);
            self.bitplane_output_cursor = (self.bitplane_output_cursor + 1) & 511;
        }
        self.latch_collisions(window_open, 0, 0);
    }

    /// Clock Lisa's serializers through 35 ns sample `index` of a lores pixel,
    /// copying a waiting load whose comparator matches, and return the sample.
    #[inline]
    fn clock_lisa_playfield_sample(
        &mut self,
        source_pixels: u8,
        comparator_phase: u16,
        index: u16,
        load_may_be_due: bool,
    ) -> (usize, u8, u8, u8) {
        if load_may_be_due {
            self.apply_pending_shift_load_if_due(
                comparator_phase.wrapping_mul(4).wrapping_add(index),
            );
        }
        if self.bitplane_groups_shift_together() {
            self.bitplane_serial_phase += source_pixels;
            if self.bitplane_serial_phase >= 4 {
                self.bitplane_serial_phase = 0;
                self.bitplane_serial_sample = self.shift_playfield_group_source_pixel(0xFF);
            }
            self.bitplane_serial_phase_even = self.bitplane_serial_phase;
        } else {
            for (odd, planes) in [(true, 0x55), (false, 0xAA)] {
                let phase = if odd {
                    &mut self.bitplane_serial_phase
                } else {
                    &mut self.bitplane_serial_phase_even
                };
                *phase += source_pixels;
                if *phase >= 4 {
                    *phase = 0;
                    let sample = self.shift_playfield_group_source_pixel(planes);
                    let bits = (self.bitplane_serial_sample.3 & !planes) | sample.3;
                    self.bitplane_serial_sample.0 = usize::from(bits);
                    self.bitplane_serial_sample.3 = bits;
                    if odd {
                        self.bitplane_serial_sample.1 = sample.1;
                    } else {
                        self.bitplane_serial_sample.2 = sample.2;
                    }
                }
            }
        }
        let current = self.bitplane_serial_sample;
        // The held serial sample is already phased by the parallel-copy
        // and source clocks. The independently traced UAE counter emits it
        // now, without another lores delay. Keep saved history compatible.
        let cursor = usize::from(self.bitplane_output_cursor);
        self.bitplane_output_stage[cursor / 16][cursor % 16] = current;
        self.bitplane_output_cursor = (self.bitplane_output_cursor + 1) & 511;
        current
    }

    /// Clock both plane groups through one lores pixel, when they shift
    /// together and no load can reach them, and return its four samples.
    fn shift_lisa_playfield_tick(&mut self, source_pixels: u8) -> [(usize, u8, u8, u8); 4] {
        let mut samples = [self.bitplane_serial_sample; 4];
        for sample in &mut samples {
            self.bitplane_serial_phase += source_pixels;
            if self.bitplane_serial_phase >= 4 {
                self.bitplane_serial_phase = 0;
                self.bitplane_serial_sample = self.shift_playfield_group_source_pixel(0xFF);
            }
            *sample = self.bitplane_serial_sample;
            let cursor = usize::from(self.bitplane_output_cursor);
            self.bitplane_output_stage[cursor / 16][cursor % 16] = *sample;
            self.bitplane_output_cursor = (self.bitplane_output_cursor + 1) & 511;
        }
        self.bitplane_serial_phase_even = self.bitplane_serial_phase;
        samples
    }

    /// How many of the next `limit` lores pixels pass before a waiting load
    /// can be copied.
    fn lisa_ticks_between_loads(&self, comparator_phase: u16, limit: usize) -> usize {
        if !self.bpl_pending_copy_odd_planes && !self.bpl_pending_copy_even_planes {
            return limit;
        }
        let (odd_scroll, even_scroll, _) = self.bplcon1_scrolls_for_current_mode();
        let mask = self.bitplane_scroll_mask();
        let until = |scroll: u8| usize::from(scroll.wrapping_sub(comparator_phase as u8) & mask);
        limit.min(until(odd_scroll)).min(until(even_scroll))
    }

    /// Shift every plane through as many whole lores pixels as it can, up to
    /// `ticks`, while no register runs out.
    ///
    /// Returns the serial sample held on entry, followed by one for each
    /// source pixel shifted, and how many were shifted. The caller retains
    /// the samples. `None` leaves everything as it was, for the tick-by-tick
    /// path to handle.
    fn shift_lisa_playfield_ticks(
        &mut self,
        source_pixels: u8,
        ticks: usize,
    ) -> Option<([PlayfieldSample; 17], usize)> {
        if !self.bitplane_groups_shift_together()
            || !self.bitplane_serial_phase.is_multiple_of(source_pixels)
            || self.bpl_shift_delay != [0; 8]
            || self.bpl_shift_count == [0; 8]
        {
            return None;
        }
        let lisa_32 = self.bitplane_fmode & 3 != 3;
        let shown = self.shifting_planes();
        let mut count = 16;
        for plane in 0..shown {
            match self.bpl_shift_count[plane] {
                // Lisa's 32-bit register takes a queued word at once.
                0 if lisa_32 && self.bpl_fifo_len[plane] != 0 => return None,
                0 => {}
                left => count = count.min(usize::from(left)),
            }
        }
        let per_tick = usize::from(source_pixels);
        let count = ticks.min(count / per_tick) * per_tick;
        if count == 0 {
            return None;
        }

        // The next 16 bits of each plane, as one byte a plane in each half.
        let mut halves = [0u64; 2];
        for plane in 0..shown {
            if !lisa_32 && self.bpl_shift_count[plane] == 0 {
                continue;
            }
            let word = if !lisa_32 {
                self.bpl_shift[plane]
            } else if self.bitplane_fmode & 3 == 0 {
                self.bpl_shift_32[plane] as u16
            } else {
                (self.bpl_shift_32[plane] >> 16) as u16
            };
            halves[0] |= u64::from(word >> 8) << (plane * 8);
            halves[1] |= u64::from(word & 0xFF) << (plane * 8);
            self.bpl_shift[plane] = (u32::from(self.bpl_shift[plane]) << count) as u16;
            if lisa_32 {
                self.bpl_shift_32[plane] <<= count;
            }
            self.bpl_shift_count[plane] = self.bpl_shift_count[plane].saturating_sub(count as u8);
            if self.bpl_shift_count[plane] == 0
                && let Some(word) = self.pop_bpl_fifo(plane)
            {
                self.bpl_shift[plane] = word;
                self.bpl_shift_count[plane] = 16;
            }
        }
        self.shift_count = self.bpl_shift_count.iter().copied().max().unwrap_or(0);

        let bytes = halves.map(Self::pixels_from_planes);
        let mut pixels = [self.bitplane_serial_sample; 17];
        for (index, pixel) in pixels[1..=count].iter_mut().enumerate() {
            let bits = bytes[index / 8][index % 8];
            *pixel = (
                usize::from(bits),
                Self::playfield_code(bits),
                Self::playfield_code(bits >> 1),
                bits,
            );
        }
        Some((pixels, count))
    }

    /// Turn eight pixels held as one byte a plane into one byte a pixel, first
    /// pixel first. Transposes the 8 by 8 bit matrix in three swaps.
    #[inline]
    const fn pixels_from_planes(planes: u64) -> [u8; 8] {
        let mut x = planes;
        let mut swap = (x ^ (x >> 7)) & 0x00AA_00AA_00AA_00AA;
        x ^= swap ^ (swap << 7);
        swap = (x ^ (x >> 14)) & 0x0000_CCCC_0000_CCCC;
        x ^= swap ^ (swap << 14);
        swap = (x ^ (x >> 28)) & 0x0000_0000_F0F0_F0F0;
        x ^= swap ^ (swap << 28);
        x.to_be_bytes()
    }

    /// Colour indices and collisions for a tick with no sprite pixel.
    fn compose_lisa_playfield_tick(
        &mut self,
        samples: [(usize, u8, u8, u8); 4],
        playfield_gates: [bool; 4],
        sprite_gates: [bool; 4],
        pf2_palette_offset: u8,
    ) -> [u8; 4] {
        let mut colors = [0u8; 4];
        for i in 0..4 {
            // Equal inputs give equal colours, and latch the same collisions.
            if i != 0
                && samples[i] == samples[i - 1]
                && playfield_gates[i] == playfield_gates[i - 1]
                && sprite_gates[i] == sprite_gates[i - 1]
            {
                colors[i] = colors[i - 1];
                continue;
            }
            let (raw, pf1, pf2, mask) = samples[i];
            if playfield_gates[i] {
                colors[i] = self
                    .compose_playfield_pixel(raw, pf1, pf2, pf2_palette_offset)
                    .visible_color_idx as u8;
            }
            self.latch_collisions(sprite_gates[i], mask, 0);
        }
        colors
    }

    /// Output up to `out.len()` lores pixels while nothing but the serial
    /// clocks can change, and return how many were output.
    ///
    /// Stops before a sprite starts and where the bitplanes run dry. The registers must have
    /// settled, and each window level holds for the whole run. If the second
    /// value is true every pixel is background and only `out[0]` is written.
    #[allow(clippy::too_many_arguments)]
    pub fn output_steady_lisa_pixels(
        &mut self,
        beam_x: u32,
        beam_y: u32,
        playfield_open: bool,
        sprites_open: bool,
        pf2_palette_offset: u8,
        sprite_sample_period: u8,
        out: &mut [[u8; 4]],
    ) -> (usize, bool) {
        if self.max_bitplanes != 8
            || !self.sprite_runtime_line_valid
            || self.sprite_runtime_beam_y != beam_y
            || self.sprite_runtime_beam_x + 1 != beam_x * 4
            || self.spr_sample_hold != [0; 8]
            || self.spr_shift_count != [0; 8]
            || self.spr_pos_dirty != [false; 8]
        {
            return (0, false);
        }
        let mut limit = out.len();
        for sprite in 0..8 {
            let hstart = u32::from(Self::sprite_hstart(
                self.spr_pos_display[sprite],
                self.spr_ctl[sprite],
            ));
            if self.spr_armed[sprite] && hstart >= beam_x {
                limit = limit.min((hstart - beam_x) as usize);
            }
        }
        if limit == 0 {
            return (0, false);
        }
        let source_pixels = if self.bplcon0 & 0x0040 != 0 {
            4
        } else if self.bplcon0 & 0x8000 != 0 {
            2
        } else {
            1
        };
        let clear = self.lisa_playfield_is_clear();
        let done = if clear {
            self.pass_clear_lisa_playfield_ticks(source_pixels, limit, sprites_open);
            out[0] = [if playfield_open {
                (self.bplcon4 >> 8) as u8
            } else {
                0
            }; 4];
            limit
        } else {
            let mut done = 0;
            let mut last = None;
            let mut color = 0;
            while done < limit {
                let comparator_phase = (beam_x as u16 + done as u16).wrapping_sub(1);
                if self.shift_count == 0 && self.lisa_playfield_is_clear() {
                    break;
                }
                let ticks = self.lisa_ticks_between_loads(comparator_phase, limit - done);
                if ticks != 0
                    && let Some((pixels, count)) =
                        self.shift_lisa_playfield_ticks(source_pixels, ticks)
                {
                    let mut colors = [0u8; 17];
                    let first = usize::from(self.bitplane_serial_phase + source_pixels < 4);
                    for index in 1 - first..=count {
                        let sample = pixels[index];
                        if last != Some(sample) {
                            last = Some(sample);
                            let (raw, pf1, pf2, mask) = sample;
                            if playfield_open {
                                color = self
                                    .compose_playfield_pixel(raw, pf1, pf2, pf2_palette_offset)
                                    .visible_color_idx
                                    as u8;
                            }
                            self.latch_collisions(sprites_open, mask, 0);
                        }
                        colors[index] = color;
                    }
                    let ticks = count / usize::from(source_pixels);
                    let mut shifted = usize::from(self.bitplane_serial_phase);
                    let mut cursor = usize::from(self.bitplane_output_cursor);
                    for tick in &mut out[done..done + ticks] {
                        for color_out in tick {
                            shifted += usize::from(source_pixels);
                            *color_out = colors[shifted / 4];
                            self.bitplane_output_stage[cursor / 16][cursor % 16] =
                                pixels[shifted / 4];
                            cursor = (cursor + 1) & 511;
                        }
                    }
                    self.bitplane_output_cursor = cursor as u16;
                    self.bitplane_serial_sample = pixels[count];
                    done += ticks;
                    continue;
                }
                let load_may_be_due = self.lisa_shift_load_may_be_due(comparator_phase);
                let samples = if !load_may_be_due && self.bitplane_groups_shift_together() {
                    self.shift_lisa_playfield_tick(source_pixels)
                } else {
                    std::array::from_fn(|index| {
                        self.clock_lisa_playfield_sample(
                            source_pixels,
                            comparator_phase,
                            index as u16,
                            load_may_be_due,
                        )
                    })
                };
                for (color_out, sample) in out[done].iter_mut().zip(samples) {
                    if last != Some(sample) {
                        last = Some(sample);
                        let (raw, pf1, pf2, mask) = sample;
                        if playfield_open {
                            color = self
                                .compose_playfield_pixel(raw, pf1, pf2, pf2_palette_offset)
                                .visible_color_idx as u8;
                        }
                        self.latch_collisions(sprites_open, mask, 0);
                    }
                    *color_out = color;
                }
                done += 1;
            }
            done
        };
        if done != 0 {
            // Repeating a quiet tick changes only the position it reached.
            let quiet =
                self.pass_quiet_lisa_sprite_tick(beam_x + done as u32 - 1, sprite_sample_period);
            debug_assert!(quiet, "no sprite starts inside a steady run");
        }
        (done, clear)
    }

    /// [`Self::pass_clear_lisa_playfield_tick`] for `ticks` lores pixels.
    fn pass_clear_lisa_playfield_ticks(
        &mut self,
        source_pixels: u8,
        ticks: usize,
        window_open: bool,
    ) {
        // One tick leaves the serial clocks where every later one does.
        self.pass_clear_lisa_playfield_tick(source_pixels, window_open);
        let more = (ticks - 1) * 4;
        for offset in 0..more.min(512) {
            let cursor = (usize::from(self.bitplane_output_cursor) + offset) & 511;
            self.bitplane_output_stage[cursor / 16][cursor % 16] = (0, 0, 0, 0);
        }
        self.bitplane_output_cursor =
            ((usize::from(self.bitplane_output_cursor) + more) & 511) as u16;
    }

    /// Gather bits 0, 2, 4 and 6 into one playfield's four-bit code.
    #[inline]
    const fn playfield_code(bits: u8) -> u8 {
        let pairs = bits & 0x55;
        let nibbles = (pairs | (pairs >> 1)) & 0x33;
        (nibbles | (nibbles >> 2)) & 0x0F
    }

    /// Whether one pass over all the planes gives the same result as Lisa's
    /// separate passes over the odd and even groups.
    ///
    /// The groups must be at the same point in their serial period. A
    /// deferred load counts passes, and an unwritten BPLCON0 lets the legacy
    /// path choose its planes from the shift state, so both keep two passes.
    #[inline]
    fn bitplane_groups_shift_together(&self) -> bool {
        self.bitplane_serial_phase == self.bitplane_serial_phase_even
            && self.deferred_shift_load_after_source_pixels.is_none()
            && self.bplcon0 != 0
    }

    fn shift_playfield_group_source_pixel(&mut self, planes: u8) -> (usize, u8, u8, u8) {
        if self.bpl_shift_delay == [0; 8]
            && self.bplcon0 != 0
            // A count with no plane behind it is the legacy seeding below.
            && (self.shift_count == 0 || self.bpl_shift_count != [0; 8])
            && self.deferred_shift_load_after_source_pixels.is_none()
        {
            return self.shift_undelayed_planes(planes);
        }
        self.ensure_legacy_shift_state_compat();

        let mut raw_color_idx = 0usize;
        let mut pf1_code = 0u8;
        let mut pf2_code = 0u8;
        let mut plane_bits_mask = 0u8;

        let lisa_32 = self.max_bitplanes == 8 && self.bitplane_fmode & 3 != 3;
        if self.shift_count > 0 || lisa_32 {
            // Compute color index from per-plane shifter bits (MSB first),
            // honoring BPLCON1 odd/even horizontal delay.
            //
            // BPLCON0 BPU=0 means "no bitplanes displayed" (Hardware
            // Reference Manual), once a word already in the shifters has
            // run out. Real Denise then outputs COLOR00 only — see
            // WinUAE `drawing.cpp::getlinetype()`, which classifies the
            // line as `LINETYPE_BORDER` when `GET_PLANES(bplcon0) == 0`.
            // The fallback below only fires when BPLCON0 has never been
            // written (still the default `0`), preserving compatibility
            // with legacy unit tests that seed `bpl_shift[]` directly
            // and don't bother to program BPLCON0. Any program that
            // explicitly writes BPLCON0 — including BPLCON0 = $0000 —
            // takes the spec-correct path and BPU=0 blanks the playfield.
            //
            // See `knowledge/decisions/amiga-denise-bpu-zero-rendering.md`.
            let mut num_bpl = self.shifting_planes();
            if num_bpl == 0 && self.bplcon0 == 0 {
                // Legacy unit-test compatibility: BPLCON0 has never been
                // touched, so treat any seeded shift state as the active
                // plane span. Real Amiga code always sets BPLCON0 (e.g.
                // bit 9 COLOR enable) so this branch never fires for
                // ROM-driven traffic.
                num_bpl = self
                    .bpl_shift_count
                    .iter()
                    .rposition(|&c| c != 0)
                    .map(|idx| idx + 1)
                    .or_else(|| {
                        self.bpl_shift
                            .iter()
                            .rposition(|&w| w != 0)
                            .map(|idx| idx + 1)
                    })
                    .unwrap_or(0);
            }
            for plane in 0..num_bpl {
                if planes & (1 << plane) == 0 {
                    continue;
                }
                if self.bpl_shift_delay[plane] > 0 {
                    self.bpl_shift_delay[plane] -= 1;
                    continue;
                }
                if self.bpl_shift_count[plane] == 0 && !lisa_32 {
                    continue;
                }
                let bit_set = if lisa_32 {
                    let tap = if self.bitplane_fmode & 3 == 0 { 15 } else { 31 };
                    self.bpl_shift_32[plane] & (1 << tap) != 0
                } else {
                    self.bpl_shift[plane] & 0x8000 != 0
                };
                if bit_set {
                    raw_color_idx |= 1usize << plane;
                    plane_bits_mask |= 1u8 << plane;
                    if plane & 1 == 0 {
                        pf1_code |= 1u8 << (plane / 2);
                    } else {
                        pf2_code |= 1u8 << (plane / 2);
                    }
                }
                self.bpl_shift[plane] <<= 1;
                if lisa_32 {
                    self.bpl_shift_32[plane] <<= 1;
                }
                self.bpl_shift_count[plane] = self.bpl_shift_count[plane].saturating_sub(1);
                // AGA FIFO auto-reload: when a plane's shift register drains
                // and there are queued wider-fetch words, pop the next one.
                if self.bpl_shift_count[plane] == 0
                    && self.bpl_fifo_len[plane] > 0
                    && let Some(word) = self.pop_bpl_fifo(plane)
                {
                    self.bpl_shift[plane] = word;
                    self.bpl_shift_count[plane] = 16;
                }
            }
            self.shift_count = self
                .bpl_shift_count
                .iter()
                .zip(self.bpl_shift_delay.iter())
                .map(|(&count, &delay)| count.saturating_add(delay))
                .max()
                .unwrap_or(0);
        }

        if let Some(remaining) = self.deferred_shift_load_after_source_pixels {
            if remaining <= 1 {
                self.deferred_shift_load_after_source_pixels = None;
                self.trigger_shift_load();
            } else {
                self.deferred_shift_load_after_source_pixels = Some(remaining - 1);
            }
        }

        (raw_color_idx, pf1_code, pf2_code, plane_bits_mask)
    }

    fn shift_one_playfield_render_sample(&mut self, _hires: bool) -> (usize, u8, u8, u8) {
        // Hires outputs 4 source pixels per CCK (2 per output call × 2 calls).
        // Each call shifts one actual source pixel — no caching. The 16-bit
        // shift register drains in 4 CCK, matching the BPL1DAT fetch rate.
        // The 640→320 downsample uses the later pixel of each pair (handled
        // by the caller's loop overwriting raw_color_idx).
        self.shift_one_playfield_source_pixel()
    }

    pub fn output_pixel(&mut self, x: u32, y: u32) {
        self.output_pixel_with_beam(x, y, x, y);
    }

    /// Output a pixel and return its ARGB32 color.
    ///
    /// Convenience wrapper for unit tests: calls the output pipeline and
    /// returns the composited color (playfield + sprites + priority).
    pub fn output_pixel_color(&mut self, x: u32, y: u32) -> u32 {
        let debug = self.output_pixel_with_beam(x, y, x, y);
        if !debug.called {
            return 0xFF00_0000;
        }

        let mut output = 0xFF00_0000;
        for sample in 0..usize::from(debug.source_pixels_per_fb_pixel.clamp(1, 4)) {
            let playfield_rgb12 = self.resolve_color_rgb12(debug.quad_playfield_color_idx[sample]);
            let rgb12 = if debug.quad_is_sprite[sample] {
                self.palette[usize::from(debug.quad_color_idx[sample]) & 0x1F]
            } else {
                playfield_rgb12
            };
            output = Self::rgb12_to_argb32(rgb12);
        }
        output
    }

    #[allow(clippy::too_many_arguments)]
    fn output_pixel_with_beam_n_source_samples(
        &mut self,
        x: u32,
        y: u32,
        beam_x: u32,
        beam_y: u32,
        spr_beam_x: u32,
        spr_beam_y: u32,
        source_pixels_per_output_call: u8,
        playfield_gates: [bool; 4],
        sprite_gates: [bool; 4],
        pf2_palette_offset: u8,
        border_sprites_enabled: bool,
        sprite_sample_period: u8,
    ) -> DeniseOutputPixelDebug {
        // Lisa and the older chips share this composition. Compiling each
        // separately settles the chip's choices once instead of per sample.
        let compose = if self.max_bitplanes == 8 {
            Self::compose_source_samples::<true>
        } else {
            Self::compose_source_samples::<false>
        };
        compose(
            self,
            x,
            y,
            beam_x,
            beam_y,
            spr_beam_x,
            spr_beam_y,
            source_pixels_per_output_call,
            playfield_gates,
            sprite_gates,
            pf2_palette_offset,
            border_sprites_enabled,
            sprite_sample_period,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn compose_source_samples<const LISA: bool>(
        &mut self,
        x: u32,
        y: u32,
        beam_x: u32,
        beam_y: u32,
        spr_beam_x: u32,
        spr_beam_y: u32,
        source_pixels_per_output_call: u8,
        playfield_gates: [bool; 4],
        sprite_gates: [bool; 4],
        pf2_palette_offset: u8,
        border_sprites_enabled: bool,
        sprite_sample_period: u8,
    ) -> DeniseOutputPixelDebug {
        // The sprite comparator runs in *absolute* beam coordinates
        // (SPRxPOS/CTL decode to absolute raster line and lores HSTART),
        // independent of the bitplane pipeline's scroll-relative
        // `beam_x`/`beam_y`. The board passes the absolute beam position
        // here; the standalone Denise wrappers pass `beam_x`/`beam_y`
        // (in those call sites the two spaces coincide). gap #162.
        let playfield_visible_gate = playfield_gates[3];
        let lisa = LISA;
        if !lisa {
            self.sync_sprite_runtime_to_beam(spr_beam_x, spr_beam_y);
        }
        let hires = (self.bplcon0 & 0x8000) != 0;
        let source_pixels_per_fb_pixel = source_pixels_per_output_call.clamp(1, 4);
        // The usual case: the line carries straight on from the last tick,
        // and no sprite has a pixel to show in this one.
        let sprites_carry_on = lisa
            && self.sprite_runtime_line_valid
            && self.sprite_runtime_beam_y == spr_beam_y
            && self.sprite_runtime_beam_x + 1 == spr_beam_x * 4;
        let sprites_quiet =
            sprites_carry_on && self.pass_quiet_lisa_sprite_tick(spr_beam_x, sprite_sample_period);
        if sprites_quiet && self.lisa_playfield_is_clear() {
            self.pass_clear_lisa_playfield_tick(
                source_pixels_per_fb_pixel,
                sprite_gates.contains(&true),
            );
            let background = (self.bplcon4 >> 8) as u8;
            let colors = playfield_gates.map(|open| if open { background } else { 0 });
            return DeniseOutputPixelDebug {
                called: true,
                beam_x,
                beam_y,
                requested_x: x,
                requested_y: y,
                hires,
                source_pixels_per_fb_pixel,
                output_samples_per_fb_pixel: 4,
                quad_samples: [DeniseSourcePixelDebug::default(); 4],
                plane_bits_mask: 0,
                final_color_idx: colors[3],
                quad_playfield_color_idx: colors,
                quad_color_idx: colors,
                quad_is_sprite: [false; 4],
                playfield_visible_gate,
            };
        }
        let mut quad_samples = [(0usize, 0u8, 0u8); 4];
        let mut quad_samples_debug = [DeniseSourcePixelDebug::default(); 4];
        let mut collision_samples = [0u8; 4];
        let mut plane_bits_mask = 0u8;
        // The BPLCON1 scroll comparator determines when pending BPL data is
        // copied into the shift register. In WinUAE, the copy check happens
        // AFTER pixel output within each half-CCK iteration, so newly copied
        // data appears on the following output tick. Our model performs the
        // copy before output, so the OCS/ECS baseline uses the absolute
        // `beam_x - 1` phase. Lisa checks each group at every native period,
        // then retains its fixed output transport delay after the shifter.
        // Lisa's wider copy boundary belongs to the physical Denise counter.
        // A DDF-relative origin aliases the 16-bit boundary but displaces
        // wider hires fetches when DDF starts halfway through their period.
        let comparator_phase = (if lisa { spr_beam_x } else { beam_x } as u16).wrapping_sub(1);

        // Commit BPL1DAT-triggered pending loads BEFORE shifting pixels out,
        // matching real hardware where the parallel load replaces the shift
        // register contents before the next serial output.
        if !lisa {
            self.apply_pending_shift_load_if_due(comparator_phase);
        }

        // The four samples share the comparator's whole-pixel part, so one
        // test settles whether a waiting load can reach the shifters here.
        let load_may_be_due = lisa && self.lisa_shift_load_may_be_due(comparator_phase);

        if sprites_quiet && !load_may_be_due && self.bitplane_groups_shift_together() {
            let samples = self.shift_lisa_playfield_tick(source_pixels_per_fb_pixel);
            let colors = self.compose_lisa_playfield_tick(
                samples,
                playfield_gates,
                sprite_gates,
                pf2_palette_offset,
            );
            for (index, &(raw, pf1, pf2, mask)) in samples.iter().enumerate() {
                quad_samples_debug[index * usize::from(source_pixels_per_fb_pixel) / 4] =
                    DeniseSourcePixelDebug {
                        raw_color_idx: raw as u8,
                        pf1_code: pf1,
                        pf2_code: pf2,
                    };
                plane_bits_mask |= mask;
            }
            return DeniseOutputPixelDebug {
                called: true,
                beam_x,
                beam_y,
                requested_x: x,
                requested_y: y,
                hires,
                source_pixels_per_fb_pixel,
                output_samples_per_fb_pixel: 4,
                quad_samples: quad_samples_debug,
                plane_bits_mask,
                final_color_idx: colors[3],
                quad_playfield_color_idx: colors,
                quad_color_idx: colors,
                quad_is_sprite: [false; 4],
                playfield_visible_gate,
            };
        }

        let output_periods = if lisa { 4 } else { source_pixels_per_fb_pixel };
        for index in 0..usize::from(output_periods) {
            let current = if lisa {
                self.clock_lisa_playfield_sample(
                    source_pixels_per_fb_pixel,
                    comparator_phase,
                    index as u16,
                    load_may_be_due,
                )
            } else {
                let sample = self.shift_one_playfield_render_sample(hires);
                if self.hires_clock_lingers() {
                    self.shift_one_playfield_render_sample(hires);
                }
                sample
            };
            let (raw, pf1, pf2, mask) = current;
            quad_samples[index] = (raw, pf1, pf2);
            let source_index = if lisa {
                index * usize::from(source_pixels_per_fb_pixel) / 4
            } else {
                index
            };
            quad_samples_debug[source_index] = DeniseSourcePixelDebug {
                raw_color_idx: raw as u8,
                pf1_code: pf1,
                pf2_code: pf2,
            };
            collision_samples[index] = mask;
            plane_bits_mask |= mask;
        }

        let mut sprite_pixels = [None; 4];
        let mut sprite_masks = [0; 4];
        let mut any_sprite = false;
        let superhires_sprites = !lisa && self.superhires_sprites();
        let second_codes = self.spr_current_code;
        let sprite_samples = match (lisa, sprites_quiet) {
            (true, true) => 0,
            (true, false) => 4,
            (false, _) => 1 + usize::from(superhires_sprites),
        };
        let codes = (sprites_carry_on && !sprites_quiet)
            .then(|| self.step_lisa_sprite_tick(spr_beam_x, sprite_sample_period));
        for i in 0..sprite_samples {
            if let Some(codes) = &codes {
                self.spr_current_code = codes[i];
                if i != 0 && codes[i] == codes[i - 1] && sprite_gates[i] == sprite_gates[i - 1] {
                    sprite_pixels[i] = sprite_pixels[i - 1];
                    sprite_masks[i] = sprite_masks[i - 1];
                    continue;
                }
            } else if lisa {
                self.sync_lisa_sprite_sample(
                    spr_beam_x * 4 + i as u32,
                    spr_beam_y,
                    sprite_sample_period,
                );
            } else if superhires_sprites {
                self.spr_current_code = if i == 0 {
                    self.spr_output_stage
                } else {
                    second_codes
                };
            }
            // A sprite pixel and a collision both need a non-zero code.
            if self.spr_current_code != [0; 8]
                && ((sprite_gates[i] && self.sprite_bpl1dat_enabled) || border_sprites_enabled)
            {
                sprite_pixels[i] = self.sprite_pixel(beam_x, beam_y);
                sprite_masks[i] = self.collision_group_mask(beam_x, beam_y);
                any_sprite = true;
            }
        }
        if !lisa && !superhires_sprites {
            sprite_pixels[1] = sprite_pixels[0];
            sprite_masks[1] = sprite_masks[0];
        }
        if any_sprite {
            let mut counted_groups = 0u8;
            for sp in sprite_pixels.iter().flatten() {
                let bit = 1 << sp.sprite_group;
                if counted_groups & bit == 0 {
                    self.spr_pixels_rendered[sp.sprite_group] =
                        self.spr_pixels_rendered[sp.sprite_group].saturating_add(1);
                    counted_groups |= bit;
                }
            }
        }

        // Cache BPLCON2 priority positions for sprite resolution (avoids
        // re-borrowing &self through a closure while &mut self is live).
        let bplcon2 = self.bplcon2;

        let resolve_sprite_priority =
            |pf: &PlayfieldPixel, sp: &Option<SpritePixel>| -> (usize, bool) {
                let mut c = pf.visible_color_idx;
                let mut from_sprite = false;
                if let Some(s) = sp {
                    if let Some(front_pf) = pf.front_playfield {
                        let pf_pos = match front_pf {
                            PlayfieldId::Pf1 => usize::from(bplcon2 & 0x0007),
                            PlayfieldId::Pf2 => usize::from((bplcon2 >> 3) & 0x0007),
                        }
                        .min(4);
                        if s.sprite_group < pf_pos {
                            c = s.palette_idx;
                            from_sprite = true;
                        }
                    } else {
                        c = s.palette_idx;
                        from_sprite = true;
                    }
                }
                (c, from_sprite)
            };

        let output_samples_per_fb_pixel = if lisa { 4 } else { source_pixels_per_fb_pixel };
        let mut quad_playfield_color_idx = [0u8; 4];
        let mut quad_color_idx = [0u8; 4];
        let mut quad_is_sprite = [false; 4];
        let mut previous_source = 0;
        let mut previous_sprite = 0;
        for i in 0..usize::from(output_samples_per_fb_pixel) {
            let source = if lisa {
                i
            } else {
                i * usize::from(source_pixels_per_fb_pixel)
                    / usize::from(output_samples_per_fb_pixel)
            };
            let sprite = if lisa {
                i
            } else if superhires_sprites {
                i / 2
            } else {
                0
            };
            // Equal inputs give equal colours, and latch the same collisions.
            if i != 0
                && sprite_pixels[sprite] == sprite_pixels[previous_sprite]
                && sprite_masks[sprite] == sprite_masks[previous_sprite]
                && quad_samples[source] == quad_samples[previous_source]
                && collision_samples[source] == collision_samples[previous_source]
                && playfield_gates[i] == playfield_gates[i - 1]
                && sprite_gates[i] == sprite_gates[i - 1]
            {
                quad_playfield_color_idx[i] = quad_playfield_color_idx[i - 1];
                quad_color_idx[i] = quad_color_idx[i - 1];
                quad_is_sprite[i] = quad_is_sprite[i - 1];
                previous_source = source;
                previous_sprite = sprite;
                continue;
            }
            previous_source = source;
            previous_sprite = sprite;
            let pf = if playfield_gates[i] {
                let (raw, pf1, pf2) = quad_samples[source];
                self.compose_playfield_pixel(raw, pf1, pf2, pf2_palette_offset)
            } else {
                PlayfieldPixel {
                    visible_color_idx: 0,
                    front_playfield: None,
                }
            };
            // Preserve the existing collision window while allowing an
            // external BPL1DAT write to reach the playfield output.
            self.latch_collisions(
                sprite_gates[i],
                collision_samples[source],
                sprite_masks[sprite],
            );
            let (color, is_sprite) = resolve_sprite_priority(&pf, &sprite_pixels[sprite]);
            quad_playfield_color_idx[i] = pf.visible_color_idx as u8;
            quad_color_idx[i] = color as u8;
            quad_is_sprite[i] = is_sprite;
        }
        let last = usize::from(output_samples_per_fb_pixel) - 1;
        for i in usize::from(output_samples_per_fb_pixel)..4 {
            quad_playfield_color_idx[i] = quad_playfield_color_idx[last];
            quad_color_idx[i] = quad_color_idx[last];
            quad_is_sprite[i] = quad_is_sprite[last];
        }
        let color_idx = quad_color_idx[last];

        DeniseOutputPixelDebug {
            called: true,
            beam_x,
            beam_y,
            requested_x: x,
            requested_y: y,
            hires,
            source_pixels_per_fb_pixel,
            output_samples_per_fb_pixel,
            quad_samples: quad_samples_debug,
            plane_bits_mask,
            final_color_idx: color_idx,
            quad_playfield_color_idx,
            quad_color_idx,
            quad_is_sprite,
            playfield_visible_gate,
        }
    }

    pub fn output_pixel_with_beam_and_playfield_gate(
        &mut self,
        x: u32,
        y: u32,
        beam_x: u32,
        beam_y: u32,
        playfield_visible_gate: bool,
    ) -> DeniseOutputPixelDebug {
        let hires = (self.bplcon0 & 0x8000) != 0;
        let shres = (self.bplcon0 & 0x0040) != 0;
        let source_pixels_per_output_call = if shres {
            4
        } else if hires {
            2
        } else {
            1
        };
        self.output_pixel_with_beam_n_source_samples(
            x,
            y,
            beam_x,
            beam_y,
            beam_x,
            beam_y,
            source_pixels_per_output_call,
            [playfield_visible_gate; 4],
            [playfield_visible_gate; 4],
            8,
            false,
            4,
        )
    }

    /// Output one pixel with the sprite comparator driven by *absolute*
    /// beam coordinates (`spr_beam_x` in lores units, `spr_beam_y` the
    /// raster line), separate from the bitplane pipeline's scroll-relative
    /// `beam_x`/`beam_y`. The board uses this so DMA-driven sprites — whose
    /// SPRxPOS/CTL HSTART/VSTART are absolute — position correctly against
    /// the real beam rather than the data-fetch-relative pipeline. gap #162.
    #[allow(clippy::too_many_arguments)]
    pub fn output_pixel_with_beam_sprite_coords(
        &mut self,
        x: u32,
        y: u32,
        beam_x: u32,
        beam_y: u32,
        spr_beam_x: u32,
        spr_beam_y: u32,
        playfield_visible_gate: bool,
    ) -> DeniseOutputPixelDebug {
        self.output_pixel_with_beam_sprite_coords_and_display_controls(
            x,
            y,
            beam_x,
            beam_y,
            spr_beam_x,
            spr_beam_y,
            playfield_visible_gate,
            8,
            false,
            4,
        )
    }

    /// Compose a raster tick with the caller's display controls.
    /// Lisa supplies BPLCON3.PF2OF and the ECSENA-gated BRDRSPRT selector.
    /// OCS/ECS callers use offset 8 and hide sprites outside the window.
    /// Lisa supplies SPRES's serial period in 35 ns samples (4, 2 or 1).
    /// OCS/ECS retain the original lores sequencer.
    #[allow(clippy::too_many_arguments)]
    pub fn output_pixel_with_beam_sprite_coords_and_display_controls(
        &mut self,
        x: u32,
        y: u32,
        beam_x: u32,
        beam_y: u32,
        spr_beam_x: u32,
        spr_beam_y: u32,
        playfield_visible_gate: bool,
        pf2_palette_offset: u8,
        border_sprites_enabled: bool,
        sprite_sample_period: u8,
    ) -> DeniseOutputPixelDebug {
        self.output_pixel_with_sample_gates_and_display_controls(
            x,
            y,
            beam_x,
            beam_y,
            spr_beam_x,
            spr_beam_y,
            [playfield_visible_gate; 4],
            pf2_palette_offset,
            border_sprites_enabled,
            sprite_sample_period,
        )
    }

    /// OCS and ECS Denise output latched BPLxDAT while their horizontal
    /// window is open, including when Agnus's vertical DMA window is closed.
    #[allow(clippy::too_many_arguments)]
    pub fn output_pixel_with_ocs_window_levels(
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
        self.compose_output_samples(
            x,
            y,
            beam_x,
            beam_y,
            spr_beam_x,
            spr_beam_y,
            horizontal_gates,
            horizontal_gates.map(|gate| gate && vertical_dma_window),
            8,
            false,
            4,
        )
    }

    /// Compose each Lisa output sample using its own display-window level.
    #[allow(clippy::too_many_arguments)]
    pub fn output_pixel_with_sample_gates_and_display_controls(
        &mut self,
        x: u32,
        y: u32,
        beam_x: u32,
        beam_y: u32,
        spr_beam_x: u32,
        spr_beam_y: u32,
        playfield_gates: [bool; 4],
        pf2_palette_offset: u8,
        border_sprites_enabled: bool,
        sprite_sample_period: u8,
    ) -> DeniseOutputPixelDebug {
        self.compose_output_samples(
            x,
            y,
            beam_x,
            beam_y,
            spr_beam_x,
            spr_beam_y,
            playfield_gates,
            playfield_gates,
            pf2_palette_offset,
            border_sprites_enabled,
            sprite_sample_period,
        )
    }

    /// Compose samples with independent playfield and sprite window levels.
    #[allow(clippy::too_many_arguments)]
    pub fn compose_output_samples(
        &mut self,
        x: u32,
        y: u32,
        beam_x: u32,
        beam_y: u32,
        spr_beam_x: u32,
        spr_beam_y: u32,
        playfield_gates: [bool; 4],
        sprite_gates: [bool; 4],
        pf2_palette_offset: u8,
        border_sprites_enabled: bool,
        sprite_sample_period: u8,
    ) -> DeniseOutputPixelDebug {
        let hires = (self.bplcon0 & 0x8000) != 0;
        let shres = (self.bplcon0 & 0x0040) != 0;
        let source_pixels_per_output_call = if shres {
            4
        } else if hires {
            2
        } else {
            1
        };
        self.output_pixel_with_beam_n_source_samples(
            x,
            y,
            beam_x,
            beam_y,
            spr_beam_x,
            spr_beam_y,
            source_pixels_per_output_call,
            playfield_gates,
            sprite_gates,
            pf2_palette_offset,
            border_sprites_enabled,
            sprite_sample_period,
        )
    }

    pub fn output_pixel_with_beam(
        &mut self,
        x: u32,
        y: u32,
        beam_x: u32,
        beam_y: u32,
    ) -> DeniseOutputPixelDebug {
        self.output_pixel_with_beam_and_playfield_gate(x, y, beam_x, beam_y, true)
    }
}

impl Default for DeniseOcs {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    //! Inline tests covering symbols that are private to this module —
    //! the legacy `shift_one_playfield_source_pixel` raw-pixel iterator
    //! and the `ham_prev_rgb` private state machine. Tests that exercise
    //! only the public Denise API live under `tests/` as integration
    //! files.

    use super::*;

    #[test]
    fn a_sprite_tick_matches_four_single_samples() {
        let mut seed = 0x1234_5678_9ABC_DEF1_u64;
        let mut random = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 16
        };
        let mut shown = 0;
        let mut whole = DeniseOcs::new();
        whole.max_bitplanes = 8;
        for _ in 0..400 {
            whole.reset_sprite_line_runtime(50);
            let period = [1, 2, 4][random() as usize % 3];
            whole.spr_width = [16, 32, 64][random() as usize % 3];
            for sprite in 0..8 {
                whole.spr_armed[sprite] = random() % 4 != 0;
                whole.spr_data[sprite] = random() << 32 | random() & 0xFFFF_FFFF;
                whole.spr_datb[sprite] = random() << 32 | random() & 0xFFFF_FFFF;
                whole.spr_pos[sprite] = random() as u16 & 0x3F;
                whole.spr_pos_dirty[sprite] = true;
                whole.spr_ctl[sprite] = random() as u16 & 0x99;
            }
            let mut single = whole.clone();
            let mut replayed = whole.clone();
            for lores_x in 0..100 {
                if random() % 16 == 0 {
                    let sprite = random() as usize % 8;
                    let (armed, pos) = (random() % 2 == 0, random() as u16 & 0x7F);
                    for denise in [&mut whole, &mut single] {
                        denise.spr_armed[sprite] = armed;
                        denise.spr_pos[sprite] = pos;
                        denise.spr_pos_dirty[sprite] = true;
                    }
                }
                let codes = whole.step_lisa_sprite_tick(lores_x, period);
                for (index, codes) in codes.iter().enumerate() {
                    single.step_lisa_sprite_sample(lores_x * 4 + index as u32, period);
                    assert_eq!(*codes, single.spr_current_code);
                    shown += usize::from(*codes != [0; 8]);
                }
                let state = |denise: &DeniseOcs| {
                    (
                        (denise.spr_shift_data, denise.spr_shift_datb),
                        (denise.spr_shift_count, denise.spr_sample_hold),
                        (denise.spr_sample_phase, denise.spr_sample_delay),
                        (denise.spr_current_code, denise.spr_pos_display),
                        denise.spr_pos_dirty,
                    )
                };
                assert_eq!(state(&whole), state(&single));
            }
            // Catching up from the start of a line gives the same state too.
            let mut stepped = replayed.clone();
            let last = random() as u32 % 400;
            replayed.sprite_runtime_line_valid = false;
            replayed.sync_lisa_sprite_sample(last, 50, period);
            stepped.reset_sprite_line_runtime(50);
            for x in 0..=last {
                stepped.step_lisa_sprite_sample(x, period);
            }
            assert_eq!(replayed.spr_current_code, stepped.spr_current_code);
            assert_eq!(replayed.spr_sample_phase, stepped.spr_sample_phase);
            assert_eq!(replayed.spr_sample_hold, stepped.spr_sample_hold);
            assert_eq!(replayed.spr_sample_delay, stepped.spr_sample_delay);
            assert_eq!(replayed.spr_shift_count, stepped.spr_shift_count);
            assert_eq!(replayed.spr_shift_data, stepped.spr_shift_data);
            assert_eq!(replayed.spr_shift_datb, stepped.spr_shift_datb);
            assert_eq!(replayed.sprite_runtime_beam_x, last);
        }
        assert!(shown > 10_000, "only {shown} samples showed a sprite");
    }

    #[test]
    fn pixels_come_out_of_the_planes_top_bit_first() {
        // Planes 1 and 8 of eight pixels: one bit each, first and last.
        let planes = 0x80 | 0x01 << 56;
        assert_eq!(
            DeniseOcs::pixels_from_planes(planes),
            [0x01, 0, 0, 0, 0, 0, 0, 0x80]
        );
    }

    #[test]
    fn aga_keeps_the_dual_playfield_index_with_ham_set() {
        // AGA composes through compose_playfield_pixel but decodes HAM in its
        // own resolver; the OCS/ECS HAM-with-DPF rule must not reach it.
        let mut denise = DeniseOcs::new();
        denise.max_bitplanes = 8;
        denise.bplcon0 = 0x6C00; // six planes, HAM and DBLPF
        let pixel = denise.compose_playfield_pixel(0b01_0101, 7, 0, 8);
        assert_eq!(pixel.visible_color_idx, 7);
    }

    #[test]
    fn ham_still_decodes_in_dual_playfield() {
        // BPLCON0: six planes, HAM and DBLPF (emu198x/emu198x#2503).
        let mut denise = DeniseOcs::new();
        denise.bplcon0 = 0x6C00;
        denise.set_palette(3, 0x0123);
        denise.set_palette(7, 0x0F0F);
        denise.begin_beam_line();

        // Planes 1 and 3: playfield 1 code 3, HAM control 00. A plain
        // lookup uses the dual-playfield index.
        let lookup = denise.compose_playfield_pixel(0b00_0101, 3, 0, 8);
        assert_eq!(
            denise.resolve_color_rgb12(lookup.visible_color_idx as u8),
            0x0123
        );

        // Add plane 5: playfield 1 code 7 and HAM control 01. Blue is
        // modified with the dual-playfield index 7, not raw planes 1-4 (0101)
        // and not a lookup of palette entry 7. vAmigaTS block3 on an A500
        // shows this (emu198x/emu198x#2503).
        let modify = denise.compose_playfield_pixel(0b01_0101, 7, 0, 8);
        assert_eq!(
            denise.resolve_color_rgb12(modify.visible_color_idx as u8),
            0x0127
        );
    }

    #[test]
    fn the_last_pair_that_armed_a_sprite_outlives_the_terminator() {
        let mut denise = DeniseOcs::new();
        // VSTART $63, HSTART $9C, VSTOP $73: a pointer on screen.
        denise.write_sprite_pos(0, 0x634E);
        denise.write_sprite_ctl(0, 0x7300);
        // Sprite DMA then loads the 0/0 terminator, POS first.
        denise.write_sprite_pos(0, 0);
        denise.write_sprite_ctl(0, 0);
        let sprite = denise.diagnostic_snapshot().sprites[0];
        assert_eq!((sprite.position, sprite.control), (0, 0));
        assert_eq!(
            (sprite.last_shown_position, sprite.last_shown_control),
            (0x634E, 0x7300)
        );
        assert_eq!(sprite.shown_count, 1);
    }

    #[test]
    fn a_sprite_parked_above_line_20_is_not_taken_as_shown() {
        let mut denise = DeniseOcs::new();
        denise.write_sprite_pos(0, 0x0000);
        denise.write_sprite_ctl(0, 0x3C00); // VSTART 0, VSTOP 60
        assert_eq!(denise.diagnostic_snapshot().sprites[0].shown_count, 0);
    }

    fn collect_raw_source_pixels(denise: &mut DeniseOcs, count: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(count);
        for _ in 0..count {
            let (raw, _, _, _) = denise.shift_one_playfield_source_pixel();
            out.push(raw as u8);
        }
        out
    }

    #[test]
    fn diagnostic_snapshot_copies_pipeline_state_without_consuming_it() {
        let mut denise = DeniseOcs::new();
        denise.bplcon0 = 0x9000;
        denise.bplcon1 = 0x0040;
        denise.clxdat = 0x1234;
        denise.load_bitplane(0, 0xA55A);
        denise.push_bpl_fifo(0, 0x1111);
        denise.queue_shift_load_from_bpl1dat();
        denise.write_sprite_pos(2, 0x3456);
        denise.write_sprite_ctl(2, 0x789A);
        denise.write_sprite_data_wide(2, 0x1122_3344_5566_7788);

        let first = denise.diagnostic_snapshot();
        let second = denise.diagnostic_snapshot();

        assert_eq!(first, second);
        assert_eq!(first.clxdat, 0x1234);
        assert_eq!(denise.peek_clxdat(), 0x1234);
        assert_eq!(first.bitplanes.holding_data[0], 0xA55A);
        assert_eq!(first.bitplanes.staged_fetch_tails[0][0], 0x1111);
        assert!(first.bitplanes.pending_copy_odd_planes);
        assert_eq!(first.sprites[2].position, 0x3456);
        assert_eq!(first.sprites[2].control, 0x789A);
        assert_eq!(first.sprites[2].data, 0x1122_3344_5566_7788);
    }

    #[test]
    fn a_save_reads_back_in_both_layouts_and_only_the_old_one_carries_the_raster() {
        use crate::snapshot_layout::with_layout_before_raster_removal;

        let mut denise = DeniseOcs::new();
        denise.palette[3] = 0x0ABC;
        denise.bplcon0 = 0x5200;
        let state = denise.diagnostic_snapshot();

        let now = postcard::to_allocvec(&denise).expect("encode");
        assert!(now.len() < 16 * 1024, "{} bytes", now.len());
        let old = with_layout_before_raster_removal(|| postcard::to_allocvec(&denise))
            .expect("encode the old layout");
        // Five bytes a pixel, then the count, width and height.
        assert_eq!(old.len() - now.len(), 1816 * 624 * 5 + 3 + 2 + 2);

        let restored: DeniseOcs = postcard::from_bytes(&now).expect("decode");
        assert_eq!(restored.diagnostic_snapshot(), state);
        let (restored, rest): (DeniseOcs, _) =
            with_layout_before_raster_removal(|| postcard::take_from_bytes(&old))
                .expect("decode the old layout");
        assert_eq!(restored.diagnostic_snapshot(), state);
        assert!(rest.is_empty());
        assert_eq!(postcard::to_allocvec(&restored).expect("encode"), now);
    }

    #[test]
    fn pending_bitplane_load_commits_on_the_next_output_tick() {
        let mut denise = DeniseOcs::new();
        denise.bplcon0 = 0x1000; // one lowres bitplane
        denise.bplcon1 = 0;
        denise.begin_beam_line();
        denise.load_bitplane(0, 0x8000);
        denise.queue_shift_load_from_bpl1dat();

        let first = denise.output_pixel_with_beam(0, 0, 0, 0);
        let second = denise.output_pixel_with_beam(1, 0, 1, 0);

        assert_eq!(first.quad_playfield_color_idx[0], 0);
        assert_eq!(second.quad_playfield_color_idx[0], 1);
        assert!(
            !denise
                .diagnostic_snapshot()
                .bitplanes
                .pending_copy_odd_planes,
            "the delayed comparator must eventually commit the pending BPL1DAT load",
        );
    }

    #[test]
    fn hires_bplcon1_barrel_shift_applies_on_every_load() {
        let mut denise = DeniseOcs::new();
        denise.bplcon0 = 0x9000; // HIRES + 1 bitplane
        denise.bplcon1 = 0x0002; // odd planes scroll by two lores clocks (four hires pixels)
        denise.begin_beam_line();

        // First load: prev=0, raw=0x8000, combined=(0<<16|0x8000)>>4 = 0x0800
        denise.bpl_data[0] = 0x8000;
        denise.trigger_shift_load();
        assert_eq!(
            collect_raw_source_pixels(&mut denise, 16),
            vec![0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            "first hires shift load of the line should honor BPLCON1 barrel-shift delay"
        );

        // Second load: prev=0x8000, raw=0x8000, combined=(0x8000<<16|0x8000)>>4 = 0x0800
        // Barrel shift carries the same scroll offset on every load for smooth scrolling.
        denise.bpl_data[0] = 0x8000;
        denise.trigger_shift_load();
        assert_eq!(
            collect_raw_source_pixels(&mut denise, 16),
            vec![0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            "subsequent hires shift loads apply the same barrel-shift scroll for smooth scrolling"
        );
    }

    #[test]
    fn hires_bplcon1_masks_high_scroll_bit() {
        let mut denise = DeniseOcs::new();
        denise.bplcon0 = 0x9000; // HIRES + 1 bitplane
        denise.bplcon1 = 0x000A; // PF1H = 10 -> two lores clocks (four hires pixels)
        denise.begin_beam_line();

        denise.bpl_data[0] = 0x8000;
        denise.trigger_shift_load();

        let first_six = collect_raw_source_pixels(&mut denise, 6);
        assert_eq!(
            first_six,
            vec![0, 0, 0, 0, 1, 0],
            "hires scroll masks the high nibble bit and keeps two-pixel increments"
        );
        assert_eq!(denise.last_shift_load_debug().odd_scroll, 4);
    }

    #[test]
    fn lowres_bplcon1_uses_previous_word_carry_on_later_shift_loads() {
        let mut denise = DeniseOcs::new();
        denise.bplcon0 = 0x1000; // 1 bitplane, lowres
        denise.bplcon1 = 0x0001; // odd planes scroll by 1 pixel
        denise.begin_beam_line();

        denise.bpl_data[0] = 0x0001;
        denise.trigger_shift_load();
        let _ = collect_raw_source_pixels(&mut denise, 16);

        denise.bpl_data[0] = 0x0000;
        denise.trigger_shift_load();

        assert_eq!(
            denise.last_shift_load_debug().planes[0].shift_loaded,
            0x8000,
            "lowres BPLCON1 should barrel-shift across the previous/current fetched words"
        );
        let first_four = collect_raw_source_pixels(&mut denise, 4);
        assert_eq!(first_four, vec![1, 0, 0, 0]);
    }

    #[test]
    fn ham_line_start_resets_to_color00() {
        let mut denise = DeniseOcs::new();
        denise.bplcon0 = 0x6800;
        denise.set_palette(0, 0x123);

        // Pollute ham_prev_rgb
        denise.ham_prev_rgb = 0xFFF;

        denise.begin_beam_line();
        // After line start, prev should be COLOR00
        let rgb = denise.resolve_color_rgb12(0x10); // control=01, data=0 → modify blue to 0
        assert_eq!(rgb, 0x120); // 0x123 with blue=0
    }

    // Priority codes 5-7 (emu198x/emu198x#2502). Each case below is one the
    // vAmigaTS A500 photos show: invprio0 (single playfield), invprio3 (HAM
    // with dual playfield) and dualpf9 (dual playfield).

    #[test]
    fn invalid_pf2p_drops_planes_1_to_4_where_plane_5_is_set() {
        let mut denise = DeniseOcs::new();
        denise.bplcon0 = 0x5200; // five planes
        denise.bplcon2 = 0x0038; // PF2P 7
        let idx = |d: &DeniseOcs, raw| d.compose_playfield_pixel(raw, 0, 0, 8).visible_color_idx;
        assert_eq!(idx(&denise, 0b1_0011), 0b1_0000);
        assert_eq!(idx(&denise, 0b0_0011), 0b0_0011);

        denise.bplcon2 = 0x0020; // PF2P 4 is valid
        assert_eq!(idx(&denise, 0b1_0011), 0b1_0011);

        denise.bplcon2 = 0x0007; // PF1P 7 does not apply to a single playfield
        assert_eq!(idx(&denise, 0b1_0011), 0b1_0011);
    }

    #[test]
    fn invalid_pf2p_keeps_a_ham_single_playfield() {
        let mut denise = DeniseOcs::new();
        denise.bplcon0 = 0x6A00; // six planes, HAM
        denise.bplcon2 = 0x0038; // PF2P 7
        let pixel = denise.compose_playfield_pixel(0b01_0011, 0, 0, 8);
        assert_eq!(pixel.visible_color_idx, 0b01_0011);
    }

    #[test]
    fn invalid_dual_playfield_priority_draws_colour_0_where_that_playfield_is_in_front() {
        let mut denise = DeniseOcs::new();
        denise.bplcon0 = 0x4600; // four planes, DBLPF
        // Playfield 1 code 1 (plane 1), playfield 2 code 2 (plane 4).
        let both = 0b1001;
        let pf2_only = 0b1000;

        denise.bplcon2 = 0x0005; // PF1P 5, playfield 1 in front
        let pixel = denise.compose_playfield_pixel(both, 1, 2, 8);
        assert_eq!(
            pixel.visible_color_idx, 0,
            "playfield 1 covers playfield 2 with colour 0"
        );
        assert_eq!(pixel.front_playfield, Some(PlayfieldId::Pf1));
        let pixel = denise.compose_playfield_pixel(pf2_only, 0, 2, 8);
        assert_eq!(pixel.visible_color_idx, 10, "playfield 2 is still drawn");

        denise.bplcon2 = 0x0028; // PF2P 5
        let pixel = denise.compose_playfield_pixel(pf2_only, 0, 2, 8);
        assert_eq!(pixel.visible_color_idx, 0);
        let pixel = denise.compose_playfield_pixel(both, 1, 2, 8);
        assert_eq!(
            pixel.visible_color_idx, 1,
            "playfield 1 in front is still drawn"
        );
    }

    #[test]
    fn invalid_dual_playfield_priority_keeps_the_ham_control_bits() {
        let mut denise = DeniseOcs::new();
        denise.bplcon0 = 0x6C00; // six planes, HAM and DBLPF
        denise.bplcon2 = 0x0005; // PF1P 5
        let pixel = denise.compose_playfield_pixel(0b01_0101, 7, 0, 8);
        assert_eq!(pixel.visible_color_idx, 0b01_0000);
    }
}
