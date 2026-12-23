//! Retroflux arcade core. MVS, standard CPS-1 and Namco maze boards.
#![forbid(unsafe_code)]

// Declare each scalar register list once, in wire order. Compound devices
// handle their own children, variable spans and invariants separately.
macro_rules! registers {
    ($($field:ident),+ $(,)?) => {
        fn save_registers(&self, w: &mut retroflux_state::Writer<'_>) -> retroflux_state::Result<()> {
            $(w.write(&self.$field)?;)+
            Ok(())
        }

        fn load_registers(&mut self, r: &mut retroflux_state::Reader<'_>) -> retroflux_state::Result<()> {
            $(self.$field = r.read()?;)+
            Ok(())
        }
    };
}

mod arcade;
mod audio;
mod catalog;
pub mod cps;
#[cfg(any(test, feature = "diagnostics"))]
pub mod cps3;
mod fixture;
mod m68k;
mod machine;
mod media;
pub mod mvs;
pub mod pac;
#[cfg(feature = "profile")]
pub mod profile;
mod yamaha;
mod z80;

pub use arcade::Core;
pub use fixture::{Fixture, REVERSE};
