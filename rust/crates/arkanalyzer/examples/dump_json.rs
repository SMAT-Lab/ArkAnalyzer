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

use arkanalyzer::{DumpFormat, Scene, SceneConfig, dump_project};
use std::io::Write;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let project = std::env::args().nth(1).expect("usage: dump_json <project-dir>");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(&project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    let json = dump_project(&mut scene, DumpFormat::Json)?;
    std::io::stdout().write_all(json.as_bytes())?;
    Ok(())
}
