use std::fmt;

pub type Result<T> = std::result::Result<T, DdlError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DdlError {
    message: String,
}

impl DdlError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for DdlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for DdlError {}
