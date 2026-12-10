# OCS Denise and BPLCON0 bit 6

1. Use the OCS and ECS BPLCON0 tables in the shared Commodore Amiga reference and cross-check the video resolution decoder in the local vAmiga source. Compare an alternating bitplane's actual output on OCS with and without bit 6 set.
2. Correct OCS register ingress in the Denise crate's `src/chip.rs` and `src/denise_chip.rs`, including the input mirrored by the board. Keep the ECS write in the ECS wrapper so shared pixel code can still render its super-hires mode. Qualify both register paths and cover direct ECS writes.
3. Run the Denise workspace checks. Track the A500 integration against emu198x/emu198x#2499. Inspect Agnus separately because it also consumes BPLCON0 for fetch cadence.

The Amiga Hardware Reference Manual (2nd edition, Commodore-Amiga / Addison-Wesley, 1989) lists bit 6 as unused on OCS. The project's reference notes (unpublished) list it as SHRES on ECS and later. The A500 hardware photo in emu198x/emu198x#2499 shows its black columns continuing through lines that write bit 6.

Before the fix, the alternating lores bitplane produced the color indices `[1, 0, 1, 0]` after a write of `$1040`, consuming four source pixels in a single lores tick. After the fix, the write and board mirror both produce the normal OCS lores and hires widths. The Super Denise control still produces four distinct colors from a SHRES register write. Format, Clippy and all 243 workspace tests pass.
