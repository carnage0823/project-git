//! A small local server that outside AI agents connect to, using the Model Context Protocol.
//!
//! Agents can read the state of the project on screen and ask for changes. They can't
//! approve anything: [`Host`] has no way to, so no message could ever lead there.

mod protocol;
mod server;
#[cfg(test)]
mod tests;
mod tools;

use std::path::Path;

use branchboard_core::action::{Action, Decision, Proposal};
use branchboard_core::{Repository, Result};
pub use server::AgentServer;

/// What the app lets agents reach. Must never include approving.
pub trait Host: Send + Sync + 'static {
    /// The project on screen. Agents can reach no other.
    fn project(&self) -> Option<Repository>;
    /// Who works in a folder, if the person said so.
    fn label(&self, folder: &Path) -> Option<String>;
    /// Asks the person. `agent` is what the agent calls itself, which proves nothing.
    fn propose(&self, repository: Repository, agent: String, action: Action) -> Result<Proposal>;
    fn decision(&self, id: u64) -> Decision;
    /// Offers a text for the box where the person describes their changes. Saves nothing.
    fn offer_message(&self, folder: &Path, message: String);
}
