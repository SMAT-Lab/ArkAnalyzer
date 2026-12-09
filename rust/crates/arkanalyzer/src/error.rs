use std::fmt;

#[derive(Debug)]
pub enum ArkError {
    Config(String),
    Io(String),
    Parse(String),
    Unsupported(String),
    InvalidHandle(String),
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

pub type Result<T> = std::result::Result<T, ArkError>;
