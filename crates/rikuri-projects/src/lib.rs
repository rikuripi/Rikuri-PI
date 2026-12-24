//! Where projects are (Stage Plan S01.06, Architecture §24): what an address
//! may be ([`Place`]), and what is in a project's folder now ([`look`]).
//!
//! Reading a project never implies running it, so nothing here starts a
//! process, and what a folder says about itself is data.

mod look;
mod place;

pub use look::{Found, Git, Miss, look};
pub use place::{Place, PlaceError, PlaceKind, device_name};
