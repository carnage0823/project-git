//! Branchboard's core: reading Git repositories and changing them safely.
//!
//! Every change goes through [`action::ActionDesk`], whoever asks for it. This crate
//! has no knowledge of the desktop shell, so all of it can be tested on its own.

pub mod account;
pub mod action;
pub mod diff;
mod error;
pub mod files;
mod git;
pub mod overview;
mod repository;
pub mod snapshot;
mod watch;

pub use error::{Error, ErrorKind, Result};
pub use git::{Git, GitVersion};
pub use repository::{Head, Repository};
pub use watch::ProjectWatcher;
