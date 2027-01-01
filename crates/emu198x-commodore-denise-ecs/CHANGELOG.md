# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.4](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-ecs-v0.2.3...emu198x-commodore-denise-ecs-v0.2.4) - 2027-01-01

### Fixed

- finish a word on screen after BPLCON0 drops its bitplane
- *(ocs)* apply a mid-line scroll change three pixels later, as an A500 does

## [0.2.3](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-ecs-v0.2.2...emu198x-commodore-denise-ecs-v0.2.3) - 2026-12-31

### Fixed

- draw super-hires sprites at their real width on ECS
- show super-hires screens whole and in the right colours on ECS

## [0.2.0](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-ecs-v0.1.12...emu198x-commodore-denise-ecs-v0.2.0) - 2026-12-28

### Performance

- *(denise)* [**breaking**] drop the raster framebuffer nothing draws to

## [0.1.12](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-ecs-v0.1.11...emu198x-commodore-denise-ecs-v0.1.12) - 2026-12-26

### Performance

- draw several OCS and ECS pixels at once

## [0.1.11](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-ecs-v0.1.10...emu198x-commodore-denise-ecs-v0.1.11) - 2026-12-26

### Changed

- use `emu198x-commodore-denise-ocs` 0.1.11

## [0.1.10](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-ecs-v0.1.9...emu198x-commodore-denise-ecs-v0.1.10) - 2026-12-25

### Performance

- Let Lisa output a run of steady pixels at once

## [0.1.7](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-ecs-v0.1.6...emu198x-commodore-denise-ecs-v0.1.7) - 2026-12-14

### Fixed

- keep manually loaded playfields visible outside the vertical DMA window

## [0.1.5](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-ecs-v0.1.4...emu198x-commodore-denise-ecs-v0.1.5) - 2026-12-06

### Fixed

- *(denise)* ignore the super-hires bit on OCS

## [0.1.4](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-ecs-v0.1.3...emu198x-commodore-denise-ecs-v0.1.4) - 2026-12-04

### Fixed

- decode HAM when dual playfield is also set, through emu198x-commodore-denise-ocs 0.1.4, which this crate wraps


## [0.1.3](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-ecs-v0.1.2...emu198x-commodore-denise-ecs-v0.1.3) - 2026-12-04

### Fixed

- blank the ECS border when BPLCON3 BRDRBLNK is set

## [0.1.2](https://github.com/emu198x/commodore-denise/compare/emu198x-commodore-denise-ecs-v0.1.1...emu198x-commodore-denise-ecs-v0.1.2) - 2026-12-04

### Fixed

- read the ECS border-control enable from BPLCON0, not BPLCON3

## [0.1.1] - 2026-12-01

### Added

- `DeniseChip` for `DeniseEcs`, moved here from the Amiga family's glue
  crate now that the trait belongs to `emu198x-commodore-denise-ocs`.

### Changed

- Released from its own repository, [emu198x/commodore-denise](https://github.com/emu198x/commodore-denise), with its history.

## 0.1.0

### Added

- First release under the `emu198x-commodore-denise-ecs` name. Until now the crate was
  `commodore-denise-ecs`, versioned with the Emu198x suite and unpublished; the entries below are from that name.

### Added

- Expose the live `BPLCON3.EXTBLKEN` selector through a read-only accessor
- Expose serialized raw, in-flight and display-visible ECSENA/EXTBLKEN
  selector state

### Fixed

- Delay routed CSYNC blanking through three CCK samples and the final half-CCK stage, preserving both edges and in-flight state

- Propagate BPLCON0.ECSENA and BPLCON3.EXTBLKEN through the normal
  one-CCK display path; the saved output mirror adds no extra half-CCK

## [0.2.0](https://github.com/emu198x/emu198x/releases/tag/commodore-denise-ecs-v0.2.0) - 2026-06-04

### Other

- *(release)* independent per-machine versioning, baseline 0.2.0
- A1200 Stage U: AGA palette + BPLCON3 routing — and what's left
- Open Emu198x for public release
- Wire AmigaEcs machine + AmigaEcsRuntime; reclassify A500+ as ECS
- Lift commodore-agnus-ecs and commodore-denise-ecs from archive
