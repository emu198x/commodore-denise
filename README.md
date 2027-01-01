# commodore-denise

Commodore's Denise: the Amiga's pixel shifter, playfield compositor and
sprite engine, as Rust crates you can use on their own. There is one crate for
each generation of the chip, each built on the one before.

| Crate | Chip | Registry |
|---|---|---|
| [`emu198x-commodore-denise-ocs`](https://github.com/emu198x/commodore-denise/tree/main/crates/emu198x-commodore-denise-ocs) | OCS Denise | [crates.io](https://crates.io/crates/emu198x-commodore-denise-ocs) |
| [`emu198x-commodore-denise-ecs`](https://github.com/emu198x/commodore-denise/tree/main/crates/emu198x-commodore-denise-ecs) | ECS Super Denise | [crates.io](https://crates.io/crates/emu198x-commodore-denise-ecs) |
| [`emu198x-commodore-denise-aga`](https://github.com/emu198x/commodore-denise/tree/main/crates/emu198x-commodore-denise-aga) | AGA Lisa | [crates.io](https://crates.io/crates/emu198x-commodore-denise-aga) |

Part of [Emu198x](https://emu198x.github.io/), a family of cycle-accurate
retro-computing emulators. The Amiga machines (OCS, ECS and AGA) use it.

## What it models

- **`emu198x-commodore-denise-ocs`:** the bitplane shifter, the playfield
  compositor and the eight sprites, with palette lookup. It also defines
  `DeniseChip`, the surface a board drives on any Denise. All three crates
  implement it, so one board can be written for all three.
- **`emu198x-commodore-denise-ecs`:** Super Denise, built on the OCS crate.
  It adds BPLCON3 and the ECS display modes.
- **`emu198x-commodore-denise-aga`:** Lisa, built on the ECS crate. It adds
  the 256-entry 24-bit palette, HAM8, BPLCON4 (the bitplane XOR and the sprite
  bank), sprites 16, 32 and 64 pixels wide chosen by FMODE, CLXCON2, and
  Lisa's programmable horizontal blanking. It reports the DENISEID that
  tells Kickstart 3.x it is on an AGA machine.

The chips own no bus and make no callbacks. The board hands each one register
writes, bitplane and sprite data and timing strobes between ticks.

Each crate models one chip of its generation. The source names the OCS chip
as the 8362 and the ECS chip as the 8373, and it does not distinguish
revisions within a generation. I have not checked whether any revision
behaves differently.

## Using it

```rust
use emu198x_commodore_denise_ocs::{DeniseChip, DeniseOcs};

let denise = DeniseOcs::new();
let id = denise.deniseid();
```

`DeniseEcs::new()` and `DeniseAga::new()` build the other two chips. The
[API documentation](https://docs.rs/emu198x-commodore-denise-ocs) is on
docs.rs, as are the pages for the
[ECS](https://docs.rs/emu198x-commodore-denise-ecs) and
[AGA](https://docs.rs/emu198x-commodore-denise-aga) crates.

## How it is checked

Each row is a group of tests in the
`tests/` directory of the
[OCS](https://github.com/emu198x/commodore-denise/tree/main/crates/emu198x-commodore-denise-ocs/tests) or
[AGA](https://github.com/emu198x/commodore-denise/tree/main/crates/emu198x-commodore-denise-aga/tests)
crate, and says only what the test file's own header says. The ECS crate has
no `tests/` directory; its tests sit in its source. "Reference emulators"
means WinUAE, FS-UAE or Minimig, which are implementations, not measurements
of hardware.

| Area | Checked against |
|---|---|
| Sprites and collision detection (OCS) | *Amiga Hardware Reference Manual*: 4-1, 4-5, 3-21, the sprite control figure and the CLXDAT table |
| HAM, extra half-brite and dual playfield (OCS) | *Amiga Hardware Reference Manual*: 2-3, 3-10 and 3-18 |
| BPLCON pipeline (OCS) | Earlier Denise code from an archive, kept as the specification. The header names no hardware source |
| Shift-register load, fixed blanking, register dispatch (OCS) | No source named in the test header |
| Collision latch with BP7 and BP8 (AGA) | Truth tables from Minimig and WinUAE |
| Dual-playfield offsets (AGA) | WinUAE and Minimig lookup tables |
| Mid-line scroll (AGA) | FS-UAE |
| Mid-line scroll (OCS) | An A500 photograph of vAmigaTS `BPLCON1/timing1` |
| A word whose plane BPLCON0 drops (OCS, AGA) | A500 and A1200 photographs of vAmigaTS `Agnus/DDF/DDF` and `bplcon_rmb` |
| Sprite clocks (AGA) | A neutral A1200 DMA probe |
| Border sprites, register stages, bitplane XOR timing (AGA) | No source named in the test header |

No test here compares the crates pixel by pixel with a recording from a real
Amiga. Where photographs are named, I read the timing off them by eye.

## Known accuracy bugs

Every Emu198x chip shares one issue tracker, in the
[emulator's repository](https://github.com/emu198x/emu198x/issues?q=is%3Aissue%20is%3Aopen%20label%3Achip%3Acommodore-denise),
where Denise's issues carry the `chip:commodore-denise` label. This list
was last checked against it on 10 December 2026.

- **The picture moves with DDFSTRT in 4-pixel steps instead of 16.** When
  DDFSTRT is not a multiple of 8, the picture starts at the exact DDFSTRT.
  Hardware keeps it on a 16-pixel grid. Photographs of real hardware confirm
  the grid.
  ([emu198x#2489](https://github.com/emu198x/emu198x/issues/2489))
- **Bitplane data the Copper writes outside the vertical window is not
  shown.** Hardware draws it. The issue notes that OCS and ECS Denise have no
  vertical window of their own, and the playfield output is gated on
  Agnus's.
  ([emu198x#2494](https://github.com/emu198x/emu198x/issues/2494))
- **The playfield-to-playfield collision bit is set outside the display
  window.** Hardware detects collisions only inside it.
  ([emu198x#2504](https://github.com/emu198x/emu198x/issues/2504))

## Uncertainties

These are places where I don't know that the crates are right.

- **HAM with dual playfield, and one priority case, on AGA.** The OCS and ECS
  behaviour is fixed against vAmigaTS and A500 photos. Lisa decodes HAM in
  its own resolver, and I have read no A1200 evidence for these cases.
- **Super-hires with dual playfield or HAM on ECS.** The Hardware Reference
  Manual allows dual playfield there and rules HAM out, without giving the
  colour registers either one uses. Super Denise keeps the ordinary lookup.
- **When Super Denise sees a BPLCON1 write.** OCS Denise and Lisa both apply
  it three lores pixels later, which photographs confirm. Here Super Denise
  applies it at once, because I have no photograph of one.
  ([emu198x#2687](https://github.com/emu198x/emu198x/issues/2687))
- **Changing resolution in mid-line on OCS.** After hires gives way to lores,
  the shifter keeps the hires rate for one colour clock, as A500 photographs
  show. They also show the lores output starting one colour clock earlier than
  an Emu198x board presents the write, and the shifter keeping the lores rate
  for about three lores pixels after a change to hires. Neither is modelled.
  ([emu198x#2815](https://github.com/emu198x/emu198x/issues/2815))
- **When a changed plane count reaches the copy on OCS.** In vAmigaTS
  `bplcon_rmb`, an A500 photograph has the step at each edge three scroll
  positions later than an Emu198x A500 does, so the count takes effect about
  three lores pixels too early here. Lisa's steps match an A1200 photograph.
  ([emu198x#2815](https://github.com/emu198x/emu198x/issues/2815))
- **Collisions while a dropped plane finishes its word.** An A500 photograph
  of vAmigaTS `sprcoll8` shows the whole word and CLXDAT bit 0 set. The crates
  get both by comparing the dropped plane as clear. I don't know that this is
  why the real chip sets the bit.
- **Dropping a plane in mid-word on Super Denise.** OCS Denise and Lisa finish
  a word already in the shifters. Super Denise blanks at once here, because I
  have no photograph of one.
  ([emu198x#2815](https://github.com/emu198x/emu198x/issues/2815))
- **Reference emulators stand in for hardware in several AGA tests.** See the
  table above. Where a test follows WinUAE, FS-UAE or Minimig, it shows the
  crate agrees with them, not with a real Lisa.

## Not modelled

Super Denise can place a sprite on 70 ns steps in super-hires (SPRxCTL bit 4).
The ECS crate places every sprite on a whole lores pixel.

## Reporting a difference from real hardware

Open an issue on
[emu198x/emu198x](https://github.com/emu198x/emu198x/issues/new/choose),
whether you use these crates on their own or inside the emulator. This
repository takes pull requests but not issues, so that every report is in
one place and nobody has to know which chip is at fault before filing.

The most useful reports name the Amiga model and chip revision, include the
program or register sequence, and say what real hardware does and how you
know: a manual page, a recording, or a test from a suite such as vAmigaTS.

## Contributing

See the [contributing guide](https://github.com/emu198x/.github/blob/main/CONTRIBUTING.md).
A fix should cite the hardware source it follows and come with a test that
fails without it.

## Releases and licence

Each crate is versioned on its own and bumps only when it changes; see the
changelogs in the
[OCS](https://github.com/emu198x/commodore-denise/blob/main/crates/emu198x-commodore-denise-ocs/CHANGELOG.md),
[ECS](https://github.com/emu198x/commodore-denise/blob/main/crates/emu198x-commodore-denise-ecs/CHANGELOG.md) and
[AGA](https://github.com/emu198x/commodore-denise/blob/main/crates/emu198x-commodore-denise-aga/CHANGELOG.md)
crates. Releases go through release-plz: merging its release pull request
tags the crates and publishes them.

Licensed GPL-2.0-or-later.
