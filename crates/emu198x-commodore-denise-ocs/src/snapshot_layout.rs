//! Positional postcard compatibility with saves made before version 0.2.
//!
//! The chip then held a full-raster framebuffer that nothing drew to, so every
//! save carried 1,133,184 black pixels and the buffer's dimensions.

use std::cell::Cell;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

const WIDTH: u32 = 1816;
const HEIGHT: u32 = 624;
const BLACK: u32 = 0xFF00_0000;

thread_local! {
    static WITH_RASTER: Cell<bool> = const { Cell::new(false) };
}

struct Scope(bool);

impl Drop for Scope {
    fn drop(&mut self) {
        WITH_RASTER.with(|flag| flag.set(self.0));
    }
}

/// Run `f` with the postcard chip layout from when it held the raster.
pub fn with_layout_before_raster_removal<R>(f: impl FnOnce() -> R) -> R {
    let _scope = Scope(WITH_RASTER.with(|flag| flag.replace(true)));
    f()
}

/// The removed raster's place in the chip's layout: nothing, except in the old
/// layout.
#[derive(Clone, Copy)]
pub(crate) struct RemovedRaster;

struct BlackRaster;

impl Serialize for BlackRaster {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(std::iter::repeat_n(BLACK, (WIDTH * HEIGHT) as usize))
    }
}

impl Serialize for RemovedRaster {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if WITH_RASTER.with(Cell::get) {
            (BlackRaster, WIDTH, HEIGHT).serialize(serializer)
        } else {
            serializer.serialize_unit()
        }
    }
}

impl<'de> Deserialize<'de> for RemovedRaster {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        if WITH_RASTER.with(Cell::get) {
            <(Vec<u32>, u32, u32)>::deserialize(deserializer)?;
        } else {
            <()>::deserialize(deserializer)?;
        }
        Ok(Self)
    }
}
