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

use arkanalyzer_core::config::SceneConfig;
use arkanalyzer_core::save::dump_file_to_ir;
use arkanalyzer_core::scene::Scene;

fn build() -> Scene {
    let project = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/m1regressions/project");
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(project, &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    scene.infer_types(1);
    scene
}

fn dump(scene: &mut Scene, name: &str) -> String {
    let file = scene
        .get_files()
        .into_iter()
        .find(|file| file.get_name(&scene.registry) == name)
        .unwrap_or_else(|| panic!("missing file {name}"));
    dump_file_to_ir(scene, &file)
}

#[test]
fn object_literal_accessors_are_parsed_as_methods() {
    let mut scene = build();
    let ir = dump(&mut scene, "fields.ts");
    assert!(ir.contains("get accessor(): string"), "{ir}");
    assert!(ir.contains("set accessor("), "{ir}");
    assert!(!ir.contains("\n  get\n"), "{ir}");
}

#[test]
fn private_field_declarations_drop_the_marker() {
    let mut scene = build();
    let ir = dump(&mut scene, "fields.ts");
    assert!(ir.contains("private static userCount: number"), "{ir}");
    assert!(ir.contains("User.[static]userCount") || ir.contains("[static]userCount = 0"), "{ir}");
    assert!(!ir.contains("static #userCount: number"), "{ir}");
}

#[test]
fn reading_an_accessor_becomes_a_getter_invoke() {
    let mut scene = build();
    let ir = dump(&mut scene, "fields.ts");
    assert!(ir.contains("Get-accessor()"), "{ir}");
}

#[test]
fn super_calls_resolve_to_the_parent_declaration() {
    let mut scene = build();
    let ir = dump(&mut scene, "base.ts");
    assert!(ir.contains("instanceinvoke super.<@project/base.ts: Animal.move(number)>"), "{ir}");
}

#[test]
fn inherited_fields_resolve_to_the_declaring_class() {
    let mut scene = build();
    let ir = dump(&mut scene, "base.ts");
    assert!(ir.contains("<@project/base.ts: Account.id>"), "{ir}");
    assert!(!ir.contains("User.id"), "{ir}");
}

#[test]
fn export_equals_is_rendered_as_a_default_export() {
    let mut scene = build();
    let ir = dump(&mut scene, "equals.ts");
    assert!(ir.contains("export {MathUtils as default};"), "{ir}");
}

#[test]
fn export_star_expands_class_members() {
    let mut scene = build();
    let ir = dump(&mut scene, "reexport.ts");
    assert!(ir.contains("export {ZipCodeValidator as mainValidator};"), "{ir}");
    assert!(!ir.contains("export {ZipCodeValidator};"), "{ir}");
    let file = scene.get_files().into_iter().find(|file| file.get_name(&scene.registry) == "reexport.ts").expect("reexport.ts");
    assert!(file.get_export_infos().iter().any(|info| info.get_export_clause_name() == "ZipCodeValidator"));
}

#[test]
fn dynamic_import_members_resolve_to_module_fields() {
    let mut scene = build();
    let ir = dump(&mut scene, "dynamic.ts");
    assert!(ir.contains("ptrinvoke import"), "{ir}");
    assert!(ir.contains("@project/mod.ts:"), "{ir}");
    assert!(!ir.contains("%unk.ZipCodeValidator"), "{ir}");
}

#[test]
fn project_namespace_variables_are_not_modelled_as_fields() {
    let mut scene = build();
    let ir = dump(&mut scene, "namespace.ts");
    assert!(ir.contains("namespace Caser"), "{ir}");
    assert!(!ir.contains("localRegex: @built-in"), "{ir}");
}

#[test]
fn starting_block_is_always_available() {
    let scene = build();
    let file = scene.get_files().into_iter().find(|file| file.get_name(&scene.registry) == "base.ts").expect("base.ts");
    let mut checked = 0;
    for class in file.get_classes(&scene.registry) {
        for method in class.get_methods(&scene.registry, true) {
            let Some(body) = method.get_body() else {
                continue;
            };
            let Some(cfg_id) = body.get_cfg() else {
                continue;
            };
            let cfg = &scene.cfgs[cfg_id as usize];
            assert!(cfg.get_starting_block(&scene.ir_arena).is_some(), "method {} has no starting block", method.get_name(&scene.registry));
            checked += 1;
        }
    }
    assert!(checked > 0);
}

#[test]
fn source_printer_emits_declarations() {
    use arkanalyzer_core::save::source_printer::dump_file_to_source;
    let mut scene = build();
    scene.infer_types(1);
    let file = scene.get_files().into_iter().find(|file| file.get_name(&scene.registry) == "base.ts").expect("base.ts");
    let source = dump_file_to_source(&mut scene, &file);
    assert!(source.contains("export class Account {"), "{source}");
    assert!(source.contains("class Animal {"), "{source}");
    assert!(source.contains("class Snake extends Animal {"), "{source}");
    assert!(source.contains("class User extends Account {"), "{source}");
    assert!(source.contains("  id: string"), "{source}");
    assert!(source.contains("move(distance: number): void {"), "{source}");
    assert!(source.contains("constructor(id: string) {"), "{source}");
    assert!(source.contains("get accountID(): string {"), "{source}");
    assert!(source.trim_end().ends_with('}'), "{source}");
}

#[test]
fn source_printer_emits_imports_and_exports() {
    use arkanalyzer_core::save::source_printer::dump_file_to_source;
    let mut scene = build();
    scene.infer_types(1);
    let file = scene.get_files().into_iter().find(|file| file.get_name(&scene.registry) == "reexport.ts").expect("reexport.ts");
    let source = dump_file_to_source(&mut scene, &file);
    assert!(!source.contains("export { ZipCodeValidator }"), "{source}");
    assert!(source.contains("export {ZipCodeValidator as mainValidator}"), "{source}");
    let dynamic = scene.get_files().into_iter().find(|file| file.get_name(&scene.registry) == "dynamic.ts").expect("dynamic.ts");
    let dynamic_source = dump_file_to_source(&mut scene, &dynamic);
    assert!(dynamic_source.contains("export class Loader {"), "{dynamic_source}");
    assert!(dynamic_source.contains("public async load(): Promise<void> {"), "{dynamic_source}");
}

#[test]
fn source_printer_emits_straight_line_bodies() {
    use arkanalyzer_core::save::source_printer::dump_file_to_source;
    let mut scene = build();
    scene.infer_types(1);
    let file = scene.get_files().into_iter().find(|file| file.get_name(&scene.registry) == "equals.ts").expect("equals.ts");
    let source = dump_file_to_source(&mut scene, &file);
    assert!(source.contains("add(a: number, b: number): number {"), "{source}");
    assert!(source.contains("a + b"), "{source}");
    assert!(source.contains("return a + b;"), "{source}");
    assert!(!source.contains("%0"), "temporaries must be folded away: {source}");
}

#[test]
fn source_printer_folds_calls_and_field_access() {
    use arkanalyzer_core::save::source_printer::dump_file_to_source;
    let mut scene = build();
    scene.infer_types(1);
    let file = scene.get_files().into_iter().find(|file| file.get_name(&scene.registry) == "flow.ts").expect("flow.ts");
    let source = dump_file_to_source(&mut scene, &file);
    assert!(source.contains("read(): number {"), "{source}");
    assert!(source.contains("return this.value;"), "{source}");
    assert!(source.contains("box.read()"), "{source}");
    assert!(source.contains("const second: number = first + 1;"), "{source}");
    assert!(source.contains("box.value = second;"), "{source}");
    assert!(!source.contains("%1"), "temporaries must be folded away: {source}");
}

#[test]
fn source_printer_keeps_default_class_functions_at_top_level() {
    use arkanalyzer_core::save::source_printer::dump_file_to_source;
    let mut scene = build();
    scene.infer_types(1);
    let file = scene.get_files().into_iter().find(|file| file.get_name(&scene.registry) == "flow.ts").expect("flow.ts");
    let source = dump_file_to_source(&mut scene, &file);
    assert!(source.contains("combine(box: Box): number {"), "{source}");
    assert!(source.contains("cross(box: Box, flag: boolean): number {"), "{source}");
    assert!(!source.contains("dflt"), "the default method must not be rendered: {source}");
}

#[test]
fn source_printer_reconstructs_branches() {
    use arkanalyzer_core::save::source_printer::dump_file_to_source;
    let mut scene = build();
    scene.infer_types(1);
    let file = scene.get_files().into_iter().find(|file| file.get_name(&scene.registry) == "branch.ts").expect("branch.ts");
    let source = dump_file_to_source(&mut scene, &file);
    assert!(source.contains("classify(value: number): string {"), "{source}");
    assert!(source.contains("if ("), "{source}");
    assert!(source.contains("label = 'positive';"), "{source}");
    assert!(source.contains("label = 'negative';"), "{source}");
    assert!(source.contains("return label;"), "{source}");
    let if_count = source.matches("if (").count();
    assert!(if_count >= 2, "each branch must render once: {source}");
}

#[test]
fn source_printer_reconstructs_loops() {
    use arkanalyzer_core::save::source_printer::dump_file_to_source;
    let mut scene = build();
    scene.infer_types(1);
    let file = scene.get_files().into_iter().find(|file| file.get_name(&scene.registry) == "loops.ts").expect("loops.ts");
    let source = dump_file_to_source(&mut scene, &file);
    assert!(source.contains("sumTo(limit: number): number {"), "{source}");
    assert!(source.contains("while ("), "{source}");
    assert!(source.contains("for (; i < limit; i = i + 1) {"), "{source}");
    assert!(source.contains("total = total + i;"), "{source}");
    assert!(source.contains("i = i + 1;"), "{source}");
    assert!(source.contains("return total;"), "{source}");
    assert!(source.contains("return count;"), "{source}");
    let while_count = source.matches("while (").count();
    let for_count = source.matches("for (").count();
    assert!(while_count >= 1, "the while loop must render once: {source}");
    assert!(for_count >= 1, "the for loop must render once: {source}");
}
