//! Branchboard's core: reading Git repositories and changing them safely.
//!
//! Every change goes through [`action::ActionDesk`], whoever asks for it. This crate
//! has no knowledge of the desktop shell, so all of it can be tested on its own.

pub mod account;
pub mod action;
pub mod check;
pub mod clash;
mod demo;
pub mod diff;
mod error;
pub mod explore;
pub mod files;
mod git;
pub mod ignore;
pub mod news;
pub mod overview;
mod repository;
pub mod snapshot;
mod text_file;
mod watch;

pub use error::{Error, ErrorKind, Result};
pub use git::{Git, GitVersion};
pub use repository::{Head, Repository};
pub use watch::ProjectWatcher;
