//! The built-in assistant.
//!
//! - Nothing is sent before the person has seen it: [`Assistant::start`] returns exactly what
//!   [`Assistant::send`] will send.
//! - Likely secrets are replaced, and files that usually hold them are left out.
//! - The assistant can only suggest an action. Suggestions go through the same preview and
//!   approval as everything else, and this crate has no way to approve one.

mod assistant;
mod context;
mod keys;
mod provider;

pub use assistant::{Assistant, Draft, Reply};
pub use context::{About, Part};
pub use keys::{Key, KeyList, KeyStore};
pub use provider::{Endpoints, Provider};

#[cfg(test)]
mod tests;
