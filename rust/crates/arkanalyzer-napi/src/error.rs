pub fn from_reason(message: impl Into<String>) -> napi::Error {
    napi::Error::from_reason(message.into())
}
