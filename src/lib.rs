//! Retroflux arcade core. The initial content path supports two MVS parents.
#![forbid(unsafe_code)]

mod arcade;
mod catalog;
#[cfg(feature = "diagnostics")]
pub mod cps;
mod fixture;
mod m68k;
mod machine;
mod media;
pub mod mvs;
#[cfg(feature = "profile")]
pub mod profile;
mod yamaha;
mod z80;

pub use arcade::Core;
pub use fixture::{Fixture, REVERSE};
