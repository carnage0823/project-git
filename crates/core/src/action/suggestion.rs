use serde::Deserialize;

use super::{Action, Keep};
use crate::ignore::{Hide, HideFor};

/// What an AI may ask for, as one flat shape that every model can fill in.
///
/// Throwing work away, deleting branches and changing accounts are left out on purpose.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Suggestion {
    pub kind: String,
    pub branch: String,
    pub message: String,
    pub paths: Vec<String>,
    pub text: String,
}

impl Suggestion {
    pub const KINDS: [&str; 9] = [
        "commit",
        "createBranch",
        "switchBranch",
        "combine",
        "setAside",
        "getUpdates",
        "upload",
        "hide",
        "resolveClash",
    ];

    /// `None` if it isn't one of these, or something it needs is missing.
    pub fn into_action(self) -> Option<Action> {
        let Self { kind, branch, message, mut paths, text } = self;
        Some(match kind.as_str() {
            "commit" => Action::Commit { message, paths },
            "createBranch" => Action::CreateBranch { name: branch, start_at: None },
            "switchBranch" => Action::SwitchBranch { name: branch },
            "combine" => Action::Combine { branch: format!("refs/heads/{branch}") },
            "setAside" => Action::SetAside { name: message },
            "getUpdates" => Action::GetUpdates,
            "upload" => Action::Upload,
            "hide" if !paths.is_empty() => Action::Hide {
                what: paths.into_iter().map(|path| Hide::File { path }).collect(),
                who: HideFor::Everyone,
                stop_tracking: false,
            },
            "resolveClash" if paths.len() == 1 => {
                Action::ResolveClash { path: paths.remove(0), keep: Keep::Text { text } }
            }
            _ => return None,
        })
    }
}
