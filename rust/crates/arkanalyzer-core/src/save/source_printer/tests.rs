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

use super::values::render_value_source;
use crate::base::ir::ValueData;
use crate::scene::Scene;

#[test]
fn phi_expr_renders_arguments() {
    let mut scene = Scene::new();
    let a = scene.ir_arena.add_named_local("a", 0);
    let b = scene.ir_arena.add_named_local("b", 0);
    let phi = scene.ir_arena.add_value(ValueData::PhiExpr(Box::new(crate::base::ir::PhiData {
        args: vec![a, b],
        arg_to_block: Vec::new(),
    })));
    let rendered = render_value_source(&scene, phi.into(), &std::collections::HashMap::new());
    assert_eq!(rendered, "phi(a, b)");
}
