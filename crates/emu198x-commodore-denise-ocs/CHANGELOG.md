# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.4](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-ocs-v0.2.3...emu198x-commodore-denise-ocs-v0.2.4) - 2027-01-01

### Fixed

- finish a word on screen after BPLCON0 drops its bitplane
- *(ocs)* apply a mid-line scroll change three pixels later, as an A500 does

## [0.2.3](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-ocs-v0.2.2...emu198x-commodore-denise-ocs-v0.2.3) - 2026-12-31

### Fixed

- draw super-hires sprites at their real width on ECS
- show super-hires screens whole and in the right colours on ECS

## [0.2.2](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-ocs-v0.2.1...emu198x-commodore-denise-ocs-v0.2.2) - 2026-12-30

### Fixed

- keep playfields from colliding on lines with no bitplane data

## [0.2.1](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-ocs-v0.2.0...emu198x-commodore-denise-ocs-v0.2.1) - 2026-12-30

### Fixed

- keep playfield collisions inside the display window

## [0.2.0](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-ocs-v0.1.12...emu198x-commodore-denise-ocs-v0.2.0) - 2026-12-28

### Performance

- *(denise)* [**breaking**] drop the raster framebuffer nothing draws to

## [0.1.12](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-ocs-v0.1.11...emu198x-commodore-denise-ocs-v0.1.12) - 2026-12-26

### Performance

- draw several OCS and ECS pixels at once

## [0.1.11](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-ocs-v0.1.10...emu198x-commodore-denise-ocs-v0.1.11) - 2026-12-26

### Performance

- *(denise)* catch Lisa's sprites up by whole pixels
- *(denise)* step Lisa's sprites a whole pixel at a time
- *(denise)* convert Lisa's bitplanes to pixels sixteen at a time

## [0.1.10](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-ocs-v0.1.9...emu198x-commodore-denise-ocs-v0.1.10) - 2026-12-25

### Performance

- Let Lisa output a run of steady pixels at once

## [0.1.9](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-ocs-v0.1.8...emu198x-commodore-denise-ocs-v0.1.9) - 2026-12-25

### Performance

- compose Lisa pixels in under half the time

## [0.1.8](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-ocs-v0.1.7...emu198x-commodore-denise-ocs-v0.1.8) - 2026-12-15

### Fixed

- let Lisa display a retained playfield tail

## [0.1.7](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-ocs-v0.1.6...emu198x-commodore-denise-ocs-v0.1.7) - 2026-12-14

### Fixed

- keep manually loaded playfields visible outside the vertical DMA window

## [0.1.6](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-ocs-v0.1.5...emu198x-commodore-denise-ocs-v0.1.6) - 2026-12-09

### Fixed

- *(denise)* let invalid playfield priorities remove playfield pixels
- *(denise)* place a single playfield among the sprites by PF2P

## [0.1.5](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-ocs-v0.1.4...emu198x-commodore-denise-ocs-v0.1.5) - 2026-12-06

### Fixed

- *(denise)* ignore the super-hires bit on OCS

## [0.1.4](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-ocs-v0.1.3...emu198x-commodore-denise-ocs-v0.1.4) - 2026-12-04

### Fixed

- keep AGA's dual-playfield index when HAM is also set
- decode HAM when dual playfield is also set

## [0.1.3] - 2026-12-01

### Changed

- Released from its own repository, [emu198x/commodore-denise](https://github.com/emu198x/commodore-denise), with its history. No change to the code since 0.1.2, which was never published to crates.io; this is the first release to carry it.

## [0.1.2] - 2026-11-30

### Changed

- Bitplane and palette test loops iterate their arrays rather than indexing
  them, for Rust 1.100's Clippy. No change to the library.

## 0.1.1

### Added

- `DeniseChip`, the surface a board-level Denise wrapper drives, with the
  `HorizontalDiwComparatorPhase`, `HorizontalBlanking` and `TimingStrobe`
  types that cross it, and its implementation for `DeniseOcs`. They moved
  here from the Amiga family's glue crate, which re-exports them, so that
  every Denise variant can implement the trait without depending on the
  glue. `TimingStrobe` is new: the strobe as Denise receives it, where the
  glue passed Agnus's own strobe type.

## 0.1.0

### Added

- Remember the last position and control word that armed each sprite, and how
  many times one has, in the sprite snapshot, so a frontend can find the
  mouse pointer after sprite DMA has loaded the 0/0 terminator

- First release under the `emu198x-commodore-denise-ocs` name. Until now the crate was
  `commodore-denise-ocs`, versioned with the Emu198x suite and unpublished; the entries below are from that name.

### Added

- Expose a side-effect-free snapshot of all implemented Denise register,
  bitplane, sprite, collision, HAM and wide-fetch pipeline state

### Fixed

- Apply Lisa window visibility to each native playfield, sprite-priority and collision sample while retaining uniform-gate entry points.

- Clock Lisa’s two playfield copies independently and freeze complete pending wide words at BPL1DAT.

- Retain Lisa’s full 32-bit shifter when switching between its 16- and 32-bit output taps, preserving bits exposed by mid-line widening

- Preserve Lisa serial phase across resolution changes, clock scroll history in 35 ns periods, and replace complete wide holding groups before fetch-width parallel copy

- Retain chipset-selected framebuffer sampling through shared board composition; Lisa uses four samples and OCS/ECS keep two

- Extend Lisa's serialized sprite clock and output queue to four 35 ns samples per lores period; OCS/ECS sequencing is unchanged

- Compose Lisa sprite priority and collisions from simultaneous hires sample codes while retaining the OCS/ECS lores sequencer

- Accept Lisa border-sprite eligibility as an output control while OCS/ECS retain their display-window and BPL1DAT gates

- Let Lisa supply its dual-playfield palette offset while OCS/ECS retain the fixed offset 8

- Compare collision conditions per actual source pixel and require the even group for single-playfield odd-group sprite collisions

- Retain Lisa sprite output codes for one further lores step, preserving comparator timing and aligning visible/collision output

- Correct independent playfield scroll fields and hires delay masking; retain Lisa serial scroll history for AGA wide fetches

- Require a current-line `BPL1DAT` arrival before normal sprite display and
  collision contribution while continuing to advance hidden sprite shifters
- Delay newly loaded sprite display and collision data by one low-resolution
  pixel after the `SPRxPOS`/`SPRxCTL` horizontal comparison
- Let armed manual sprite data repeat on every line until `SPRxCTL`
  disarms it, leaving VSTART/VSTOP lifecycle decisions to Agnus

## [0.2.0](https://github.com/emu198x/emu198x/releases/tag/commodore-denise-ocs-v0.2.0) - 2026-06-04

### Added

- AGA 64-bit bitplane wide fetch (FMODE) + fix display corruption

### Other

- *(release)* independent per-machine versioning, baseline 0.2.0
- Open Emu198x for public release
- Apply cargo fmt across in-tree edits + refresh Cargo.lock
- Cov-5c wave 2: directed-test passes across five chip crates
- Split Denise into chip / debug / viewport modules
- Add Amiga postcard snapshots across the chip stack
- fix workspace clippy and test hygiene
- land wb13 boot investigation and fixes
- Retire commodore-denise-ocs-archive: the archive is now the live crate
- Amiga restart: archive old chipsets, ship M0 (CPU + ROM + OVL)
- Lock in chip-only investigation: tests, fixes, golden framework, restart plan
- Add fresh Amiga headless baseline
