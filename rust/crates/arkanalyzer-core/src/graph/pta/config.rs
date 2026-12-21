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

//! Pointer analysis configuration.
//!
//! Ported from `src/callgraph/pointerAnalysis/PointerAnalysisConfig.ts`. The TypeScript
//! version keeps a process-wide singleton because callers use `create(...)` and then read
//! fields; no in-repo caller uses `getInstance()`, so the Rust port returns an owned value
//! instead of installing global state.

use std::fmt;
use std::path::PathBuf;

use super::pts_ds::PtsCollectionType;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PtaAnalysisScale {
    #[default]
    WholeProgram,
    MethodLevel,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ContextType {
    #[default]
    CallSite,
    Obj,
    Func,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PtaConfigError {
    KLimitTooLarge,
    OutputDirectory(String),
}

impl fmt::Display for PtaConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PtaConfigError::KLimitTooLarge => write!(formatter, "K Limit too large"),
            PtaConfigError::OutputDirectory(message) => write!(formatter, "cannot create output directory: {message}"),
        }
    }
}

impl std::error::Error for PtaConfigError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PointerAnalysisConfig {
    pub k_limit: usize,
    pub context_type: ContextType,
    pub output_directory: PathBuf,
    pub detect_type_diff: bool,
    pub dot_dump: bool,
    pub debug: bool,
    pub analysis_scale: PtaAnalysisScale,
    pub pts_collection_type: PtsCollectionType,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PtaFlags {
    pub detect_type_diff: bool,
    pub dot_dump: bool,
    pub debug: bool,
}

impl PointerAnalysisConfig {
    pub const MAX_K_LIMIT: usize = 5;

    /// Mirrors `PointerAnalysisConfig.create` with the TypeScript defaults
    /// (`kLimit`, `outputDirectory`; everything else defaulted).
    pub fn create(k_limit: usize, output_directory: impl Into<PathBuf>) -> Result<Self, PtaConfigError> {
        Self::new(
            k_limit,
            ContextType::Func,
            output_directory,
            PtaFlags::default(),
            PtaAnalysisScale::WholeProgram,
            PtsCollectionType::Set,
        )
    }

    pub fn new(
        k_limit: usize,
        context_type: ContextType,
        output_directory: impl Into<PathBuf>,
        flags: PtaFlags,
        analysis_scale: PtaAnalysisScale,
        pts_collection_type: PtsCollectionType,
    ) -> Result<Self, PtaConfigError> {
        if k_limit > Self::MAX_K_LIMIT {
            return Err(PtaConfigError::KLimitTooLarge);
        }
        let output_directory = output_directory.into();
        std::fs::create_dir_all(&output_directory).map_err(|error| PtaConfigError::OutputDirectory(error.to_string()))?;
        Ok(Self {
            k_limit,
            context_type,
            output_directory,
            detect_type_diff: flags.detect_type_diff,
            dot_dump: flags.dot_dump,
            debug: flags.debug,
            analysis_scale,
            pts_collection_type,
        })
    }

    pub fn pts_collection_ctor_name(&self) -> &'static str {
        match self.pts_collection_type {
            PtsCollectionType::Set => "PtsSet",
            PtsCollectionType::BitVector => "PtsBV",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ContextType, PointerAnalysisConfig, PtaAnalysisScale, PtaConfigError, PtaFlags};
    use crate::graph::pta::pts_ds::PtsCollectionType;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("arkanalyzer-pta-config-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn create_applies_typescript_defaults_and_makes_the_directory() {
        let dir = temp_dir("defaults");
        let config = PointerAnalysisConfig::create(2, dir.clone()).expect("config");
        assert_eq!(config.k_limit, 2);
        assert_eq!(config.context_type, ContextType::Func);
        assert_eq!(config.analysis_scale, PtaAnalysisScale::WholeProgram);
        assert_eq!(config.pts_collection_type, PtsCollectionType::Set);
        assert_eq!(config.pts_collection_ctor_name(), "PtsSet");
        assert!(!config.detect_type_diff && !config.dot_dump && !config.debug);
        assert!(dir.is_dir(), "the output directory is created");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn k_limit_above_five_is_rejected() {
        let dir = temp_dir("k-limit");
        let error = PointerAnalysisConfig::create(6, dir.clone()).expect_err("k limit 6 must fail");
        assert_eq!(error, PtaConfigError::KLimitTooLarge);
        assert_eq!(error.to_string(), "K Limit too large");
        assert!(PointerAnalysisConfig::create(5, dir.clone()).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn new_keeps_explicit_field_values() {
        let dir = temp_dir("explicit");
        let config = PointerAnalysisConfig::new(
            1,
            ContextType::CallSite,
            dir.clone(),
            PtaFlags {
                detect_type_diff: true,
                dot_dump: true,
                debug: false,
            },
            PtaAnalysisScale::MethodLevel,
            PtsCollectionType::BitVector,
        )
        .expect("config");
        assert_eq!(config.context_type, ContextType::CallSite);
        assert_eq!(config.analysis_scale, PtaAnalysisScale::MethodLevel);
        assert_eq!(config.pts_collection_type, PtsCollectionType::BitVector);
        assert_eq!(config.pts_collection_ctor_name(), "PtsBV");
        assert!(config.detect_type_diff && config.dot_dump);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
