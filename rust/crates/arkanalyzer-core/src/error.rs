use std::fmt;

/// Error returned by ArkAnalyzer core operations.
#[derive(Debug)]
pub enum ArkError {
    /// Configuration loading or validation failed.
    Config(String),
    /// A file or directory could not be read or written.
    Io(String),
    /// Source parsing failed.
    Parse(String),
    /// The requested operation is not supported.
    Unsupported(String),
    /// A native handle is invalid or no longer valid.
    InvalidHandle(String),
    /// An internal invariant was violated.
    Internal(String),
}

impl fmt::Display for ArkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ArkError::Config(message) | ArkError::Io(message) | ArkError::Parse(message) | ArkError::Unsupported(message) | ArkError::InvalidHandle(message) | ArkError::Internal(message) => {
                f.write_str(message)
            }
        }
    }
}

impl std::error::Error for ArkError {}

/// Result type used by the public API.
pub type Result<T> = std::result::Result<T, ArkError>;
