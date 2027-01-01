# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.4](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-aga-v0.2.3...emu198x-commodore-denise-aga-v0.2.4) - 2027-01-01

### Fixed

- finish a word on screen after BPLCON0 drops its bitplane
- *(ocs)* apply a mid-line scroll change three pixels later, as an A500 does

## [0.2.3](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-aga-v0.2.2...emu198x-commodore-denise-aga-v0.2.3) - 2026-12-31

### Fixed

- draw super-hires sprites at their real width on ECS
- show super-hires screens whole and in the right colours on ECS

## [0.2.2](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-aga-v0.2.1...emu198x-commodore-denise-aga-v0.2.2) - 2026-12-30

### Fixed

- keep playfields from colliding on lines with no bitplane data

## [0.2.1](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-aga-v0.2.0...emu198x-commodore-denise-aga-v0.2.1) - 2026-12-30

### Fixed

- keep playfield collisions inside the display window

## [0.2.0](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-aga-v0.1.13...emu198x-commodore-denise-aga-v0.2.0) - 2026-12-28

### Performance

- *(denise)* [**breaking**] drop the raster framebuffer nothing draws to

## [0.1.13](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-aga-v0.1.12...emu198x-commodore-denise-aga-v0.1.13) - 2026-12-26

### Other

- use `emu198x-commodore-denise-ocs` and `emu198x-commodore-denise-ecs` 0.1.12, which draw several pixels at once on the older chips; Lisa is unchanged

## [0.1.12](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-aga-v0.1.11...emu198x-commodore-denise-aga-v0.1.12) - 2026-12-26

### Performance

- draw Lisa's bitplanes and sprites in fewer steps, through `emu198x-commodore-denise-ocs` 0.1.11, which this crate wraps

## [0.1.11](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-aga-v0.1.10...emu198x-commodore-denise-aga-v0.1.11) - 2026-12-25

### Performance

- Let Lisa output a run of steady pixels at once

## [0.1.10](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-aga-v0.1.9...emu198x-commodore-denise-aga-v0.1.10) - 2026-12-25

### Performance

- compose Lisa pixels in under half the time

## [0.1.9](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-aga-v0.1.8...emu198x-commodore-denise-aga-v0.1.9) - 2026-12-15

### Fixed

- let Lisa display a retained playfield tail

## [0.1.8](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-aga-v0.1.7...emu198x-commodore-denise-aga-v0.1.8) - 2026-12-14

### Changed

- Use Denise OCS and ECS 0.1.7 for independent playfield and sprite visibility.

## [0.1.7](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-aga-v0.1.6...emu198x-commodore-denise-aga-v0.1.7) - 2026-12-09

### Fixed

- *(denise)* place a single playfield among the sprites by PF2P

## [0.1.6](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-aga-v0.1.5...emu198x-commodore-denise-aga-v0.1.6) - 2026-12-06

### Changed

- Update the shared Denise OCS and ECS crates to 0.1.5. Lisa retains its super-hires mode.

## [0.1.5](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-aga-v0.1.4...emu198x-commodore-denise-aga-v0.1.5) - 2026-12-04

### Changed

- builds on emu198x-commodore-denise-ocs 0.1.4; the HAM-with-dual-playfield rule applies to OCS and ECS only, so AGA output does not change


## [0.1.4](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-aga-v0.1.3...emu198x-commodore-denise-aga-v0.1.4) - 2026-12-04

### Changed

- Builds on emu198x-commodore-denise-ecs 0.1.3, which now blanks the ECS border for BPLCON3 BRDRBLNK. Lisa keeps its own border blanking, so AGA output does not change.


## [0.1.3](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-aga-v0.1.2...emu198x-commodore-denise-aga-v0.1.3) - 2026-12-04

### Fixed

- the ECS border-control enable is read from BPLCON0, not BPLCON3, through emu198x-commodore-denise-ecs 0.1.2, which this crate wraps


## [0.1.2] - 2026-12-01

### Changed

- Released from its own repository, [emu198x/commodore-denise](https://github.com/emu198x/commodore-denise), with its history. No change to the code since 0.1.1, which was never published to crates.io; this is the first release to carry it.

## [0.1.1] - 2026-11-30

### Changed

- A palette test fills the 24-bit palette by iterating it rather than
  indexing it, for Rust 1.100's Clippy. No change to the library.

## 0.1.0

### Added

- The crate depends only on the OCS and ECS Denise crates. `DeniseChip`,
  `HorizontalBlanking` and the timing strobe now come from
  `emu198x-commodore-denise-ocs` instead of the Amiga family's glue, and
  `retire_timing_strobe` takes that crate's `TimingStrobe`.
- `DeniseAga::vertical_blanking_mut` and `DeniseAgaVerticalBlanking::edge`
  are public, so a board can drive Lisa's blanking latch directly. The two
  tests that drive Lisa through the glue's board wrapper moved to the glue.
- First release under the `emu198x-commodore-denise-aga` name. Until now the crate was
  `commodore-denise-aga`, versioned with the Emu198x suite and unpublished; the entries below are from that name.

### Added

- Expose a complete side-effect-free diagnostic snapshot of Lisa-owned
  register, 24-bit palette, HAM8 and programmable-blanking state
- Expose Lisa's serialized early colour and normal programmable-blanking
  register propagation stages

### Fixed

- Remove an extra lores period from mid-line BPLCON4 palette-XOR timing, using the independently traced Lisa counter phase while preserving snapshot 54.

- Compare programmed horizontal blanking against the next lores counter, including all four fine samples, matching counter-traced coarse and fractional edges.

- Align window, bitplane, sprite, Copper colour and fixed blanking output with
  independently traced Denise counters, removing a reference-padding offset
  from Lisa timing while retaining fractional edges and snapshot 53 layout

- Gate fractional display-window edges through native composition and palette XOR before resolving HAM and sprite colours.

- Propagate BPLCON1 through Lisa’s normal selector stage while retaining its immediate register mirror.

- Propagate Lisa display controls through normal output stages, latch bitplane width on BPL1DAT, and delay playfield XOR at native palette selection

- Restore fixed horizontal blanking through the $05D lores edge when programmable blanking is not selected

- Preserve all 35 ns output samples, palette-write delay and fine horizontal-blank edges in the full Lisa framebuffer

- Render explicit superhires sprites and SPRxCTL quarter-lores positioning at 35 ns boundaries, including priority and collision timing

- Render explicit/automatic hires sprites independently of playfield resolution and honour SPRxCTL bit 4 positioning

- Honour ECSENA-gated BRDRBLNK as a final black output mask while retaining hidden colour, sprite and collision advancement

- Honour ECSENA-gated BRDRSPRT, allowing sprites outside DIW and before BPL1DAT while preserving their serial phase

- Decode BPLCON3.PF2OF for dual-playfield colour selection and reset Lisa to the compatible offset 8

- Preserve the full palette address when KILLEHB selects ordinary six-plane indexed output

- Route manual BPL8DAT writes to the eighth bitplane holding register and retain BPL1DAT as the copy strobe

- Decode CLXCON2 so BP7/BP8 participate in collision matching; base CLXCON writes clear the extension

- Align Lisa sprite output with its bitplane phase using retained codes rather than an HSTART coordinate offset

- Apply AGA extended and fractional scroll delays to a retained serial stream, preserving the extra output tick without shifting its copy comparator

- Drive Lisa programmable horizontal blanking from a serialized fine-phase
  comparator latch, with ECSENA and EXTBLKEN sampled at the event boundary
- Preserve immediate AGA colour-register reads while delaying display output
  by Denise's early stage plus Lisa's existing one-hires-sample stage
- Propagate Alice HBSTRT/HBSTOP copies through Lisa's normal display path

## [0.2.0](https://github.com/emu198x/emu198x/releases/tag/commodore-denise-aga-v0.2.0) - 2026-06-04

### Added

- AGA 64-bit bitplane wide fetch (FMODE) + fix display corruption

### Fixed

- DENISEID $FFF8 → $00F8 for AGA Lisa

### Other

- *(release)* independent per-machine versioning, baseline 0.2.0
- A1200 Stage U: AGA palette + BPLCON3 routing — and what's left
- A1200 Stage T: wire AGA registers to the chipset bus
- cargo fmt --all across the workspace
- Open Emu198x for public release
- A1200 Stage A: AGA chipset + Gayle + machine scaffold
