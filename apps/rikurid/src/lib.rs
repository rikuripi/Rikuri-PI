//! `rikurid`, the trusted Rikuri daemon (Stage Plan S00.07). It is the only
//! process that changes canonical state (Architecture §6.2). Clients reach
//! it through the versioned envelope in `rikuri-api`, either over its local
//! socket ([`server`]) or in-process ([`kernel::Kernel::handle`]); both run
//! the same kernel code. See `README.md` for the Module Contract.

#[cfg(all(feature = "e2-fixture", not(target_os = "linux")))]
compile_error!("the E2 fixture feature is a Linux-only experiment");

pub mod backups;
mod candidate;
pub mod crash;
#[cfg(all(feature = "e2-fixture", target_os = "linux"))]
pub mod e2_fixture;
pub mod entities;
pub mod health;
pub mod kernel;
pub mod keys;
pub mod server;
#[cfg(feature = "crash-injection")]
pub mod test_importer;

pub use kernel::{Idempotency, Kernel, KernelConfig, KernelError};
