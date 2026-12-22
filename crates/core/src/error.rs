use serde::Serialize;

pub type Result<T> = std::result::Result<T, Error>;

/// Lets the interface choose what to offer next without reading the message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorKind {
    GitMissing,
    GitTooOld,
    NotARepository,
    FolderUnavailable,
    UntrustedOwner,
    InvalidInput,
    /// The project changed between the preview and the approval.
    ChangedSincePreview,
    UnknownProposal,
    TimedOut,
    OutputTooLarge,
    GitFailed,
    WatchFailed,
    NotWritable,
    SignedOut,
    /// The account in use may not see the online copy.
    NoAccess,
    OnlineIsNewer,
    Offline,
    Keychain,
    /// The AI provider answered with something other than an answer.
    AiFailed,
}

/// A failure that can be shown to a person who does not know Git.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[error("{message}")]
pub struct Error {
    pub kind: ErrorKind,
    /// Plain language, always safe to show.
    pub message: String,
    /// Git's own words, with credentials removed. For the "Details" section.
    pub detail: Option<String>,
}

impl Error {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self { kind, message: message.into(), detail: None }
    }

    pub fn with_detail(mut self, detail: &str) -> Self {
        let detail = redact_credentials(detail.trim());
        self.detail = (!detail.is_empty()).then_some(detail);
        self
    }
}

pub(crate) fn unwritable(error: std::io::Error) -> Error {
    Error::new(
        ErrorKind::NotWritable,
        "A file could not be written. The disk may be full or protected.",
    )
    .with_detail(&error.to_string())
}

/// Replaces the `user:password` part of any URL. Git repeats remote URLs in its errors.
pub(crate) fn redact_credentials(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("://") {
        let after = start + 3;
        out.push_str(&rest[..after]);
        rest = &rest[after..];
        let end = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '/' | '\'' | '"' | '?' | '#'))
            .unwrap_or(rest.len());
        if let Some(at) = rest[..end].rfind('@') {
            out.push_str("[hidden]");
            rest = &rest[at..];
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::redact_credentials;

    #[test]
    fn hides_credentials_in_every_url() {
        assert_eq!(
            redact_credentials("fatal: 'https://me:s3cret@github.com/a/b' and http://tok@x.io/p@q"),
            "fatal: 'https://[hidden]@github.com/a/b' and http://[hidden]@x.io/p@q"
        );
    }

    #[test]
    fn leaves_ordinary_text_alone() {
        for text in ["", "no url, a@b.c", "https://github.com/a/b", "ends with ://"] {
            assert_eq!(redact_credentials(text), text);
        }
    }
}
