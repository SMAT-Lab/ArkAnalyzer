// Copyright (c) 2026 Huawei Device Co., Ltd.
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use std::io::Write;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[non_exhaustive]
pub enum LogLevel {
    Error = 0,
    Warn = 1,
    Info = 2,
    Debug = 3,
    Trace = 4,
}

impl LogLevel {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_uppercase().as_str() {
            "ERROR" => Some(Self::Error),
            "WARN" | "WARNING" => Some(Self::Warn),
            "INFO" => Some(Self::Info),
            "DEBUG" => Some(Self::Debug),
            "TRACE" => Some(Self::Trace),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Error => "ERROR",
            Self::Warn => "WARN",
            Self::Info => "INFO",
            Self::Debug => "DEBUG",
            Self::Trace => "TRACE",
        }
    }
}

static LEVEL: AtomicU8 = AtomicU8::new(LogLevel::Info as u8);

#[doc(alias = "setLogLevel")]
pub fn set_log_level(level: LogLevel) {
    LEVEL.store(level as u8, Ordering::Relaxed);
}

pub fn log_level() -> LogLevel {
    match LEVEL.load(Ordering::Relaxed) {
        0 => LogLevel::Error,
        1 => LogLevel::Warn,
        2 => LogLevel::Info,
        3 => LogLevel::Debug,
        _ => LogLevel::Trace,
    }
}

pub fn init_log_level_from_env() {
    if let Ok(value) = std::env::var("ARKANALYZER_LOG_LEVEL") {
        if let Some(level) = LogLevel::parse(&value) {
            set_log_level(level);
        }
    }
}

#[derive(Clone, Debug)]
pub struct Logger {
    module: String,
}

impl Logger {
    pub fn new(module: &str) -> Self {
        Self { module: module.to_string() }
    }

    pub fn module(&self) -> &str {
        &self.module
    }

    #[doc(alias = "isEnabled")]
    pub fn is_enabled(&self, level: LogLevel) -> bool {
        level <= log_level()
    }

    pub fn error(&self, message: &str) {
        self.log(LogLevel::Error, message);
    }

    pub fn warn(&self, message: &str) {
        self.log(LogLevel::Warn, message);
    }

    pub fn info(&self, message: &str) {
        self.log(LogLevel::Info, message);
    }

    pub fn debug(&self, message: &str) {
        self.log(LogLevel::Debug, message);
    }

    pub fn trace(&self, message: &str) {
        self.log(LogLevel::Trace, message);
    }

    fn log(&self, level: LogLevel, message: &str) {
        if !self.is_enabled(level) {
            return;
        }
        let line = format!("[{}] [{}] {}\n", level.as_str(), self.module, message);
        if let Ok(path) = std::env::var("ARKANALYZER_LOG_FILE") {
            if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                let _ = file.write_all(line.as_bytes());
                return;
            }
        }
        let _ = std::io::stderr().write_all(line.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The log level is process-global, so these tests must not interleave.
    static LOGGER_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn writes_to_configured_file() {
        let _guard = LOGGER_TEST_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let path = std::env::temp_dir().join(format!("arkanalyzer-logger-{}.log", std::process::id()));
        unsafe { std::env::set_var("ARKANALYZER_LOG_FILE", &path) };
        set_log_level(LogLevel::Info);
        Logger::new("file-test").error("written to file");
        unsafe { std::env::remove_var("ARKANALYZER_LOG_FILE") };
        let content = std::fs::read_to_string(&path).expect("log file");
        let _ = std::fs::remove_file(&path);
        assert!(content.contains("[ERROR] [file-test] written to file"), "unexpected log: {content}");
    }

    #[test]
    fn level_parsing_and_gate() {
        let _guard = LOGGER_TEST_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        assert_eq!(LogLevel::parse("debug"), Some(LogLevel::Debug));
        assert_eq!(LogLevel::parse("verbose"), None);
        set_log_level(LogLevel::Warn);
        let logger = Logger::new("test");
        assert!(logger.is_enabled(LogLevel::Error));
        assert!(logger.is_enabled(LogLevel::Warn));
        assert!(!logger.is_enabled(LogLevel::Info));
        set_log_level(LogLevel::Info);
    }
}
