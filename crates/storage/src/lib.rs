//! Where the app keeps its own things: secrets in the system keychain, the rest in files.

mod file;
mod vault;

pub use file::{read_or_default, write};
pub use vault::{Keychain, MemoryVault, Vault};
