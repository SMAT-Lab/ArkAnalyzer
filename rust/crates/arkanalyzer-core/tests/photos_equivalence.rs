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
use std::path::PathBuf;

fn build_project(tag: &str, files: &[(&str, &str)]) -> (Scene, PathBuf) {
    let root = std::env::temp_dir().join(format!("aa_eq_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for (rel, content) in files {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, content).unwrap();
    }
    let mut config = SceneConfig::new(None);
    config.build_from_project_dir(root.to_str().unwrap(), &[]);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    (scene, root)
}

fn dump_named(scene: &mut Scene, suffix: &str) -> String {
    let boundary = scene.registry.first_project_file_sig_id();
    let size = scene.registry.file_sig_canonicalizer.size();
    for id in (boundary as usize)..size {
        if let Some(file) = scene.registry.file_sig_canonicalizer.get_model(id) {
            if file.is_project_file() && file.get_name(&scene.registry).ends_with(suffix) {
                return dump_file_to_ir(scene, &file.clone());
            }
        }
    }
    String::new()
}

#[test]
fn closure_lowering_single_level() {
    let src = "class C {\n  m(): void {\n    let x = 1;\n    const f = () => { console.log(x); };\n    f();\n  }\n}\n";
    let (mut scene, root) = build_project("closure", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("%AM0$m(%closures0: [x]): void"), "nested sig must carry closure param:\n{}", ir);
    assert!(ir.contains("%closures0 = parameter0: [x]"), "closure param assign:\n{}", ir);
    assert!(ir.contains("x = %closures0.x"), "closure field read:\n{}", ir);
    assert!(ir.contains(">(%closures0)"), "call site must pass closure local:\n{}", ir);
}

#[test]
fn closure_param_shifts_existing_params() {
    let src = "class C {\n  m(): void {\n    let callback = 1;\n    const f = (result: number) => { console.log(callback, result); };\n    f(2);\n  }\n}\n";
    let (mut scene, root) = build_project("closure_param", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("result = parameter1: number"),
        "existing param must shift to index 1 after closure param inserted at 0:\n{}",
        ir
    );
    assert!(ir.contains("%closures0 = parameter0: [callback]"), "closure param at index 0:\n{}", ir);
}

#[test]
fn closure_not_applied_to_import_capture() {
    let src = "import { NavigationConstants } from './constants';\nclass C {\n  doAction(): void {\n    console.log(NavigationConstants);\n    const f = () => { console.log(NavigationConstants); };\n    f();\n  }\n}\n";
    let constants = "export const NavigationConstants = 1;\n";
    let (mut scene, root) = build_project("closure_import", &[("main.ts", src), ("constants.ts", constants)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(!ir.contains("%closures"), "import must not be captured as closure:\n{}", ir);
}

#[test]
fn builder_ternary_uses_if_protocol() {
    let src = "@Component\nstruct Foo {\n  @State flag: boolean = true;\n  build() {\n    Column() {\n    }\n    .visibility(this.flag ? Visibility.Visible : Visibility.Hidden)\n  }\n}\n";
    let (mut scene, root) = build_project("builder_ternary", &[("main.ets", src)]);
    let ir = dump_named(&mut scene, "main.ets");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("If.create()"), "builder ternary must emit If.create:\n{}", ir);
    assert!(ir.contains("If.branch()>(0)"), "branch 0:\n{}", ir);
    assert!(ir.contains("If.branch()>(1)"), "branch 1:\n{}", ir);
    assert!(ir.contains("If.pop()"), "If.pop:\n{}", ir);
    assert!(!ir.contains("ConditionalOperatorIfTrue"), "no goto-style ternary markers in builder:\n{}", ir);
}

#[test]
fn array_element_access_on_typed_field() {
    let src = "class C {\n  arr: number[] = [1, 2, 3];\n  m(): number {\n    return this.arr[1];\n  }\n}\n";
    let (mut scene, root) = build_project("array_index", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("[1]"), "numeric index on number[] field must be ArrayRef:\n{}", ir);
    assert!(!ir.contains("%unk.1>"), "must not be a dynamic field ref:\n{}", ir);
}

#[test]
fn module_alias_super_constructor() {
    let build_profile = "{\n  \"modules\": [\n    { \"name\": \"common\", \"srcPath\": \"./common\" }\n  ]\n}\n";
    let oh_pkg = "{ \"name\": \"@ohos/common\" }\n";
    let base = "export class Base {\n  x: number = 1;\n}\n";
    let main = "import lazy { Base } from '@ohos/common/src/main/ets/Base';\nexport class Derived extends Base {\n  y: number = 2;\n}\n";
    let (mut scene, root) = build_project(
        "module_super",
        &[
            ("build-profile.json5", build_profile),
            ("common/oh-package.json5", oh_pkg),
            ("common/src/main/ets/Base.ets", base),
            ("main.ets", main),
        ],
    );
    let ir = dump_named(&mut scene, "main.ets");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("Base.constructor()>()"), "derived default ctor must invoke module-alias super ctor:\n{}", ir);
}

#[test]
fn default_import_alias_super_constructor() {
    let build_profile = "{\n  \"modules\": [\n    { \"name\": \"faCard\", \"srcPath\": \"./feature/faCard\" }\n  ]\n}\n";
    let oh_pkg = "{ \"name\": \"facard\" }\n";
    let base = "export default class FormCommonAbility {\n  x: number = 1;\n}\n";
    let main = "import lazy FormAbilityCommon from 'facard/src/main/ets/FormCommonAbility';\nexport default class FormAbility extends FormAbilityCommon {\n  y: number = 2;\n}\n";
    let (mut scene, root) = build_project(
        "default_super",
        &[
            ("build-profile.json5", build_profile),
            ("feature/faCard/oh-package.json5", oh_pkg),
            ("feature/faCard/src/main/ets/FormCommonAbility.ets", base),
            ("main.ets", main),
        ],
    );
    let ir = dump_named(&mut scene, "main.ets");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("FormCommonAbility.constructor()>()"), "default-import alias super ctor must resolve:\n{}", ir);
}

#[test]
fn unknown_param_type_rendered() {
    let src = "class C {\n  m(): void {\n    const f = (listener) => { console.log(listener); };\n    f(1);\n  }\n}\n";
    let (mut scene, root) = build_project("param_unknown", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("(listener: unknown)"), "unknown-typed param must render ': unknown':\n{}", ir);
}

#[test]
fn binop_type_inference_field() {
    let src = "class C {\n  key = 'ActionButton_' + 'x';\n  n = 1 + 2;\n}\n";
    let (mut scene, root) = build_project("binop_field", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("key: string"), "string + string field must infer string:\n{}", ir);
    assert!(ir.contains("n: number"), "number + number field must infer number:\n{}", ir);
}

#[test]
fn unop_type_is_operand_type() {
    let src = "class C {\n  m(): void {\n    let flag = true;\n    let arr = [!flag, !flag];\n  }\n}\n";
    let (mut scene, root) = build_project("unop_operand", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("newarray (boolean)"), "unop type mirrors operand type (TS ArkUnopExpr.getType):\n{}", ir);
}

#[test]
fn getter_return_type_from_field() {
    let src = "class C {\n  protected _x: boolean;\n  constructor(x: boolean) {\n    this._x = x;\n  }\n  get x() {\n    return this._x;\n  }\n}\n";
    let (mut scene, root) = build_project("getter_ret", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("get x(): boolean"), "unannotated getter returning typed field must infer boolean:\n{}", ir);
}

#[test]
fn template_literal_field_type_string() {
    let src = "class C {\n  static readonly PREFIX: string = 'com.ohos';\n  static readonly MODE = `${C.PREFIX}fold`;\n}\n";
    let (mut scene, root) = build_project("tpl_field", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("MODE: string"), "template-literal field initializer must infer string:\n{}", ir);
}

#[test]
fn async_default_return_type_promise_class() {
    let src = "class C {\n  async m() {\n  }\n}\n";
    let (mut scene, root) = build_project("async_ret", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("@built-in") && ir.contains("Promise"),
        "async default return type must resolve to built-in Promise class:\n{}",
        ir
    );
    assert!(!ir.contains("Promise<void>"), "must not fall back to Promise<void> when Promise SDK class exists:\n{}", ir);
}

#[test]
fn function_type_param_declaring_class() {
    let src = "class C {\n  registerNavParam(name: string, callback: (operation: boolean) => void): void {}\n}\n";
    let (mut scene, root) = build_project("func_type_ctx", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("%AM0(operation: boolean): void"), "function-type param must emit an %AM0 declare method:\n{}", ir);
    assert!(ir.contains("C.%AM0(boolean)"), "callback type must resolve to declaring class C, not %unk:\n{}", ir);
    assert!(!ir.contains("%unk.%AM0"), "function-type declaring class must not be unknown:\n{}", ir);
}

#[test]
fn component_typeliteral_sorts_before_import() {
    let main = "/*\n * license header line one.\n * more license text to push imports down.\n */\nimport { Log } from './log';\nconst TAG: string = 'x';\n@Entry\n@Component\nstruct Index {\n  @State message: string = 'Hello';\n  build() {\n  }\n}\n";
    let log = "export class Log {\n  static info(tag: string, msg: string): void {}\n}\n";
    let (mut scene, root) = build_project("tl_order", &[("main.ets", main), ("log.ts", log)]);
    let ir = dump_named(&mut scene, "main.ets");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("typeliteral %AC0"), "component param typeliteral must exist:\n{}", ir);
    assert!(ir.contains("import {Log}"), "import must exist:\n{}", ir);
    let tl = ir.find("typeliteral %AC0").unwrap();
    let imp = ir.find("import {Log}").unwrap();
    assert!(tl < imp, "synthesized component typeliteral (pos=0) must sort before import, not after trivia-skip:\n{}", ir);
}

#[test]
fn object_literal_closure_field_type() {
    let src = "class C {\n  m(params: string): object {\n    let currentPhoto = 'x';\n    return {\n      produce: () => {\n        console.log(params, currentPhoto);\n      }\n    };\n  }\n}\n";
    let (mut scene, root) = build_project("obj_closure", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("%AM0$m([params, currentPhoto])"),
        "object-literal closure field type must reference the lowered sig with lexical env, not the old empty function type:\n{}",
        ir
    );
}

#[test]
fn anonymous_method_number_accumulates_across_methods() {
    let src = "class C {\n  a(): void {\n    let x = 1;\n    const f = () => { console.log(x); };\n    f();\n  }\n  b(): void {\n    let y = 2;\n    const g = () => { console.log(y); };\n    g();\n  }\n}\n";
    let (mut scene, root) = build_project("anon_num", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("%AM0$a"), "first closure numbered %AM0:\n{}", ir);
    assert!(ir.contains("%AM1$b"), "second method's closure must continue numbering %AM1, not reset to %AM0:\n{}", ir);
}

#[test]
fn file_level_type_alias_function_type() {
    let src = "type Callback = (x: number) => void;\nclass C {\n  m(): void {}\n}\n";
    let (mut scene, root) = build_project("type_alias_fn", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("%AM0(x: number): void"), "function-type alias must emit an %AM0 declare in the default class:\n{}", ir);
    assert!(ir.contains("%dflt.%AM0(number)"), "type alias right side must resolve to the default class function type:\n{}", ir);
    assert!(!ir.contains("%unk.%AM0"), "function-type alias declaring class must not be unknown:\n{}", ir);
}

#[test]
fn global_element_access_assignment_not_module() {
    let src = "class C {\n  m(): void {\n    const savePath: string = 'p';\n    global[savePath] = 'x';\n    console.log('after');\n  }\n}\n";
    let (mut scene, root) = build_project("global_elem", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("global.<@%unk/%unk: %unk.savePath> = 'x'"),
        "global[key] must parse as an element-access expression, not a module declaration:\n{}",
        ir
    );
    assert!(ir.contains("instanceinvoke console."), "statements after global[key] assignment must not be dropped:\n{}", ir);
}

#[test]
fn anonymous_number_accumulates_across_file_functions() {
    let src = "function f1(): void {\n  const a = () => { console.log(1); };\n}\nfunction f2(): void {\n  const b = () => { console.log(2); };\n}\n";
    let (mut scene, root) = build_project("anon_file_fn", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("%AM0$f1"), "first file-function closure numbered %AM0:\n{}", ir);
    assert!(ir.contains("%AM1$f2"), "second file-function closure must continue numbering %AM1, not reset to %AM0:\n{}", ir);
}

#[test]
fn closure_capture_excludes_outer_globals() {
    let src = "const PADDING_STR: string = '0';\nconst PADDING_NULL: string = PADDING_STR + PADDING_STR;\nconst SEPARATOR: string = ':';\nexport function formatDuration(seconds: number): string {\n  if (seconds === undefined) {\n    return PADDING_NULL + SEPARATOR + PADDING_NULL;\n  }\n  const hour = 1, minute = 2, second = 3;\n  return [hour, minute, second]\n    .map(v => v.toString().length === 1 ? PADDING_STR + v : v)\n    .filter((v, i) => v !== PADDING_NULL || i)\n    .join(SEPARATOR);\n}\n";
    let (mut scene, root) = build_project("closure_globals", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("%AM0$formatDuration(v: unknown, i: unknown)"),
        "module const used by the outer function is a global, must not be captured into the nested closure:\n{}",
        ir
    );
    assert!(!ir.contains("[PADDING_NULL]"), "PADDING_NULL must not become a closure capture field:\n{}", ir);
}

#[test]
fn array_element_invoke_return_type() {
    let src = "class C {\n  getDialog(): string[] { return []; }\n  m(): void {\n    const arr = [this.getDialog(), true];\n  }\n}\n";
    let (mut scene, root) = build_project("arr_elem_invoke", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("newarray (boolean|string[])"),
        "array element produced by a typed method call must carry the invoke return type, not unknown:\n{}",
        ir
    );
}

#[test]
fn styles_body_does_not_desync_struct_members() {
    let src = "@Component\nstruct S {\n  a(): void {\n    this.b();\n  }\n  build() {\n    Column() {\n    }\n  }\n  @Styles\n  listItemStyle() {\n    .stateStyles({\n      selected: {\n        .backgroundColor(undefined)\n      },\n      normal: {\n        .backgroundColor(undefined)\n      }\n    })\n  }\n  b(): void {\n  }\n}\n";
    let (mut scene, root) = build_project("styles_sync", &[("main.ets", src)]);
    let ir = dump_named(&mut scene, "main.ets");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("  b(): void {"), "member declared after @Styles must survive parser:\n{}", ir);
    assert!(ir.contains("S.b()>()"), "this.b() must resolve to the recovered method, not %unk:\n{}", ir);
    assert!(ir.contains("listItemStyle<T>(): T"), "@Styles method must carry virtual generic <T>(): T:\n{}", ir);
    assert!(ir.contains(".CommonInstance>"), "stateStyles attribute field must be named CommonInstance:\n{}", ir);
}

#[test]
fn object_literal_field_type_from_field_ref_initializer() {
    let src = "@Component\nstruct S {\n  progress: number = 0;\n  build() {\n    Progress({ value: this.progress, total: 100 })\n  }\n}\n";
    let (mut scene, root) = build_project("obj_field_type", &[("main.ets", src)]);
    let ir = dump_named(&mut scene, "main.ets");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("  value: number"),
        "object-literal field must inherit number type from this.progress field-ref initializer:\n{}",
        ir
    );
    assert!(ir.contains("  total: number"), "numeric-literal field must be number:\n{}", ir);
}

#[test]
fn file_level_anonymous_method_has_no_dflt_suffix() {
    let src = "export const M = [1, 2].map((x: number) => [x, x]);\n";
    let (mut scene, root) = build_project("file_anon_name", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("%AM0("), "file-level anonymous method must be named %AM0:\n{}", ir);
    assert!(!ir.contains("%AM0$%dflt"), "default declaring method (%dflt) must not add a $%dflt name suffix:\n{}", ir);
}

#[test]
fn extend_attribute_base_and_return_type() {
    let src =
        "@Extend(SymbolGlyph)\nfunction commonButtonStyle() {\n  .fontSize(12)\n}\n@Component\nstruct S {\n  build() {\n    SymbolGlyph($r(\"app.media.icon\"))\n      .commonButtonStyle()\n  }\n}\n";
    let (mut scene, root) = build_project("extend_attr", &[("main.ets", src)]);
    let ir = dump_named(&mut scene, "main.ets");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("commonButtonStyle(): void"), "@Extend return type must be void:\n{}", ir);
    assert!(
        ir.contains("SymbolGlyphInstance.<@%unk/%unk: %unk.fontSize()>"),
        "@Extend attribute base must be SymbolGlyphInstance, not empty:\n{}",
        ir
    );
}

#[test]
fn unop_type_from_field_ref_operand_before_materialization() {
    let src = "class C {\n  isSelected: boolean = false;\n  m(): void {\n    let newSelectState = !this.isSelected;\n    const arr = [newSelectState];\n  }\n}\n";
    let (mut scene, root) = build_project("unop_field_type", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("newarray (boolean)[1]"),
        "array of !this.isSelected must collect boolean element type (unop type resolved from field-ref operand before temp materialization):\n{}",
        ir
    );
}

#[test]
fn function_value_invoke_stays_unk_at_build_time() {
    let src = "type Cb = (x: number) => void;\nclass C {\n  m(callback: Cb): void {\n    callback(1);\n  }\n}\n";
    let (mut scene, root) = build_project("ptr_invoke_unk", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("ptrinvoke callback<@%unk/%unk: %unk.callback()>(1)"),
        "function-typed parameter invoke must stay name-only @%unk at build time (noinfer), not resolve from FunctionType:\n{}",
        ir
    );
}

#[test]
fn init_method_ternary_strips_conditional_dummies() {
    let src = "declare function isPc(): boolean;\nclass C {\n  static MAX: number = isPc() ? 1.45 : 1;\n}\n";
    let (mut scene, root) = build_project("init_ternary", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(!ir.contains("ConditionalOperator"), "init-method ternary must not leak ConditionalOperator dummy markers:\n{}", ir);
    assert!(ir.contains("if %0 != 0"), "the ternary condition if must remain linear:\n{}", ir);
}

#[test]
fn nested_arrow_in_try_keeps_return_in_same_block() {
    let src = "class C {\n  m(): void {\n    try {\n      const f = () => { console.log(\"x\"); };\n      f();\n    } catch (e) {\n    }\n  }\n}\n";
    let (mut scene, root) = build_project("arrow_try", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("instanceinvoke console.<@%unk/%unk: %unk.log()>('x')\n      return"),
        "arrow inside an enclosing try must keep its trailing return in the same block (no extra goto/label block):\n{}",
        ir
    );
}

#[test]
fn try_catch_return_block_dense_id() {
    let src = "class C {\n  m(): boolean {\n    try {\n      console.log(\"x\");\n    } catch (e) {\n      console.log(\"err\");\n    }\n    return false;\n  }\n}\n";
    let (mut scene, root) = build_project("try_ret_id", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("label3:\n      return false"),
        "after-try return block must get dense label3 once the dummy-finally block is pruned and IDs renumbered:\n{}",
        ir
    );
    assert!(ir.contains("label2:\n      e = caughtexception"), "catch block must keep label2:\n{}", ir);
}

#[test]
fn imported_dialog_component_custom_view_lowering() {
    let sdk_home = "/home/redx/OH_SDK/6.1/default";
    if !std::path::Path::new(&format!("{}/openharmony/ets/api/@ohos.arkui.advanced.Dialog.d.ets", sdk_home)).exists() {
        return;
    }
    let src = "import { AlertDialog } from '@ohos.arkui.advanced.Dialog';\n@Component\nstruct S {\n  @Builder\n  dlg() {\n    AlertDialog({ message: 'x' })\n  }\n  build() {\n    Column() {\n    }\n  }\n}\n";
    let root = std::env::temp_dir().join(format!("aa_eq_dialog_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("main.ets"), src).unwrap();
    let config = arkanalyzer_core::config::build_scene_config_from_project(root.to_str().unwrap(), Some(sdk_home), None);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    let ir = dump_named(&mut scene, "main.ets");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("new @%unk/%unk: AlertDialog"), "imported @CustomDialog component must lower to a new expression:\n{}", ir);
    assert!(ir.contains("AlertDialog.constructor()"), "constructor instance invoke:\n{}", ir);
    assert!(ir.contains("View.create()"), "View.create:\n{}", ir);
    assert!(ir.contains("View.pop()"), "View.pop:\n{}", ir);
}

#[test]
fn sdk_component_pop_resolves_formal_common_method() {
    let sdk_home = "/home/redx/OH_SDK/6.1/default";
    if !std::path::Path::new(&format!("{}/openharmony/ets/component/common.d.ts", sdk_home)).exists() {
        return;
    }
    let src = "@Component\nstruct S {\n  build() {\n    Column() {\n      Text('x')\n    }\n  }\n}\n";
    let root = std::env::temp_dir().join(format!("aa_eq_pop_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("main.ets"), src).unwrap();
    let config = arkanalyzer_core::config::build_scene_config_from_project(root.to_str().unwrap(), Some(sdk_home), None);
    let mut scene = Scene::new();
    scene.build_scene_from_project_dir(&config);
    let ir = dump_named(&mut scene, "main.ets");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("component/common.d.ts: Column.pop()"),
        "component pop must resolve formally to CommonMethod in component/common.d.ts via full SDK modeling and absolute-path global registration:\n{}",
        ir
    );
    assert!(ir.contains("component/common.d.ts: Text.pop()"), "Text.pop must resolve formally to component/common.d.ts:\n{}", ir);
    assert!(!ir.contains("@%unk/%unk: Column.pop()"), "component pop must not fall back to a temp signature:\n{}", ir);
}

#[test]
fn nested_closure_chain_continues_lexical_env_index() {
    let src = "function outer(a: number) {\n  const mid = (b: number) => {\n    console.log(a);\n    const inner = () => { console.log(b); };\n    inner();\n  };\n  mid(1);\n}\n";
    let (mut scene, root) = build_project("cl_chain", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("%closures0: [a]"), "middle closure captures outer local a as %closures0:\n{}", ir);
    assert!(
        ir.contains("%closures1: [b, console]"),
        "inner closure must continue the lexical-env index (%closures1) and capture console referenced by the middle closure:\n{}",
        ir
    );
}

#[test]
fn nested_closure_dfs_orders_children_before_siblings() {
    let src = "function outer(a: number, c: number) {\n  const mid = (b: number) => {\n    const inner = () => { console.log(b); };\n    inner();\n  };\n  const other = () => { console.log(c); };\n  mid(1);\n  other();\n}\n";
    let (mut scene, root) = build_project("cl_branch", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("%AM1$%AM0$outer(%closures0: [b])"),
        "depth-first traversal must number the grandchild inner closure %closures0 before the sibling other:\n{}",
        ir
    );
    assert!(ir.contains("%AM2$outer(%closures1: [c])"), "sibling other closure must follow the deeper chain as %closures1:\n{}", ir);
}

#[test]
fn nested_closure_aggregates_child_free_variables() {
    let src = "function outer(a: number, listener: number) {\n  const mid = (params: number) => {\n    console.log(a);\n    const inner = () => { console.log(listener); };\n    inner();\n  };\n  mid(1);\n}\n";
    let (mut scene, root) = build_project("cl_agg", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("%AM0$outer(%closures0: [a, listener]"),
        "middle closure must aggregate the free variable listener used only by its child inner:\n{}",
        ir
    );
    assert!(
        ir.contains("%AM1$%AM0$outer(%closures1: [listener, console])"),
        "inner closure must capture listener and console cascaded through the middle closure's lexical env:\n{}",
        ir
    );
}

#[test]
fn returned_closing_closure_gets_closure_return_type() {
    let src = "function onBackClicked(tag: string, nav: number): () => true {\n  return (): true => {\n    console.log(tag, nav);\n    return true;\n  };\n}\n";
    let (mut scene, root) = build_project("cl_ret", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("onBackClicked(tag: string, nav: number): closures: "),
        "a method returning a closure that captures free variables must render its return type as a ClosureType with the closures: prefix:\n{}",
        ir
    );
    assert!(
        ir.contains("%AM1$onBackClicked([tag, nav])"),
        "the ClosureType return type must reference the updated nested signature carrying the lexical-env capture parameter:\n{}",
        ir
    );
}

#[test]
fn closure_function_type_parameter_numbered_after_closure() {
    let src = "function outer(ms: number) {\n  const cb = (resolve: (value: number) => void): number => { resolve(ms); return 0; };\n  cb(() => {});\n}\n";
    let (mut scene, root) = build_project("cl_fnparam", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("%AM0$outer(%closures0: [ms], resolve:"), "the closure itself must take anonymous number %AM0:\n{}", ir);
    assert!(
        ir.contains("%AM1(value: number): void"),
        "the bodyless function-type method for the resolve parameter must consume the next anonymous number %AM1 after the closure, not collide with %AM0:\n{}",
        ir
    );
}

#[test]
fn array_of_closures_element_type_carries_capture_param() {
    let src = "function outer(a: number) {\n  const arr = [() => 1, () => a];\n  console.log(arr);\n}\n";
    let (mut scene, root) = build_project("cl_arr", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("%AM1$outer([a])"),
        "the array element union must reference the capturing closure's updated function type carrying the lexical-env parameter, not the stale pre-injection signature:\n{}",
        ir
    );
}

#[test]
fn switch_expression_temp_allocated_before_case_body_temps() {
    let src = "function f(o: { event: number }, a: number) {\n  switch (o.event) {\n    case 1: console.log(a); break;\n    case 2: console.log(a + 1); break;\n  }\n}\n";
    let (mut scene, root) = build_project("sw_order", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("%0 = o."),
        "the switch discriminant expression must be materialized into the first temp %0 before any case-body temp:\n{}",
        ir
    );
    assert!(ir.contains("%1 = a + 1"), "the case-body temp must follow the switch discriminant temp rather than precede it:\n{}", ir);
}

#[test]
fn object_literal_field_type_from_array_element_access() {
    let src = "function f(arr: string[]) {\n  const obj = { x: arr[0] };\n  console.log(obj);\n}\n";
    let (mut scene, root) = build_project("arr_elem_field", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("x: string"),
        "an object-literal field initialized from an array element access must infer the array's element type, not stay unknown:\n{}",
        ir
    );
}

#[test]
fn default_constructor_inherits_super_params_from_dot_test_import() {
    let base = "export class Base {\n  constructor(tag: string) {\n  }\n}\n";
    let main = "import { Base } from './Base.test';\nexport class Child extends Base {\n}\n";
    let (mut scene, root) = build_project("super_ctor", &[("Base.test.ts", base), ("main.ts", main)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("constructor(tag: string)"),
        "Child default constructor must inherit super params resolved via the './Base.test' import:\n{}",
        ir
    );
    assert!(ir.contains("Base.constructor(string)>(tag)"), "super constructor call must pass the inherited param:\n{}", ir);
}

#[test]
fn empty_try_catch_return_block_no_phantom_label() {
    let src = "class C {\n  m(): void {\n    try {\n    } catch (err) {\n      console.log(\"err\");\n    }\n  }\n}\n";
    let (mut scene, root) = build_project("empty_try_ret", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("label2:\n      return"),
        "empty-try trailing return must be dense label2 after the empty dummy-finally block is removed (no phantom label):\n{}",
        ir
    );
}

#[test]
fn return_ptrinvoke_materialized_into_temp() {
    let src = "function f(cb: (x: number) => number, x: number): number {\n  return cb(x);\n}\n";
    let (mut scene, root) = build_project("ret_ptr", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("%0 = ptrinvoke cb"), "return of a ptrinvoke must materialize into a temp:\n{}", ir);
    assert!(ir.contains("return %0"), "return must use the materialized temp:\n{}", ir);
}

#[test]
fn function_type_parameter_emits_bodyless_method_signature() {
    let src = "function f(cb: (x: number) => number, x: number): number {\n  return cb(x);\n}\n";
    let (mut scene, root) = build_project("fn_type_sig", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("%AM0(x: number): number"),
        "function-type parameter must emit a bodyless anonymous method signature:\n{}",
        ir
    );
}

#[test]
fn await_promise_result_type_unwrapped_for_array_element() {
    let src = "interface R { title: string; }\nclass C {\n  async rename(): Promise<R> { return { title: \"x\" }; }\n  async m(): Promise<void> {\n    let result = await this.rename();\n    let arr = [result, 1];\n  }\n}\n";
    let (mut scene, root) = build_project("await_unwrap", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("newarray (number|@") && ir.contains("/main.ts: R)[2]"),
        "await of Promise<R> must unwrap to R for the array element union (TS: number|R):\n{}",
        ir
    );
}

#[test]
fn for_of_iterator_initializer_merged_into_predecessor_block() {
    let src = "class C {\n  m(arr: number[]): void {\n    let updated = 0;\n    for (const x of arr) {\n      updated = updated + 1;\n    }\n  }\n}\n";
    let (mut scene, root) = build_project("for_of_merge", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("updated = 0\n      %0 = instanceinvoke arr"),
        "for-of iterator initializer must merge into the predecessor block right after updated=0:\n{}",
        ir
    );
    assert!(!ir.contains("goto label4"), "no phantom separate iterator-initializer block:\n{}", ir);
}

#[test]
fn export_default_as_expression_preserves_name_before_as() {
    let src = "export class UserUtils {\n  x: number = 0;\n}\nconst userUtils = new UserUtils();\nexport default userUtils as UserUtils;\n";
    let (mut scene, root) = build_project("export_default_as", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("export {userUtils as default}"),
        "export default <ident> as <type> must preserve the identifier name:\n{}",
        ir
    );
}

#[test]
fn for_loop_multi_stmt_initializer_stays_in_separate_block() {
    let src = "class C {\n  async m(dt: any): Promise<void> {\n    const S = dt.button.videoScreenshot();\n    for (\n      let component: any = await dt.driver.findComponent(S);\n      !component;\n      component = await dt.driver.findComponent(S)\n    ) {\n      component = undefined;\n    }\n  }\n}\n";
    let (mut scene, root) = build_project("for_loop_init", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("goto label4\n\n    label4:"),
        "multi-stmt for-loop initializer must remain in a separate pre-block (label4), not merged into label0:\n{}",
        ir
    );
    assert!(ir.contains("component = await %2\n      goto label1"), "initializer pre-block flows into the loop condition:\n{}", ir);
}

#[test]
fn local_function_type_annotation_emits_bodyless_method_signature() {
    let src = "class C {\n  m(): void {\n    let listener: () => void = undefined;\n  }\n}\n";
    let (mut scene, root) = build_project("local_fn_type", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("%AM0(): void"), "local function-type annotation must emit a bodyless anonymous method signature:\n{}", ir);
}

#[test]
fn object_keyword_cast_resolves_to_unknown() {
    let src = "class C {\n  m(editJson: any): void {\n    let extraInfo: object;\n    extraInfo = Reflect.get(editJson, 'k') as object;\n  }\n}\n";
    let (mut scene, root) = build_project("object_kw", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("extraInfo = <unknown>"),
        "object keyword cast must resolve to unknown (TS resolveTypeNode default):\n{}",
        ir
    );
}

#[test]
fn cast_type_name_shadowed_by_local_resolves_to_local_type() {
    let src = "interface updateOptionsType {\n  scale: number;\n}\nclass C {\n  m(): void {\n    let updateOptionsType = {\n      scale: 1,\n    } as updateOptionsType;\n  }\n}\n";
    let (mut scene, root) = build_project("cast_local_shadow", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("updateOptionsType = <unknown>"),
        "cast type name shadowed by a local must resolve to the local's type (unknown):\n{}",
        ir
    );
}

#[test]
fn cast_to_local_type_alias_resolves_via_alias_map() {
    let src = "class C {\n  m(): void {\n    type MyAlias = string | number;\n    let x = undefined as MyAlias;\n  }\n}\n";
    let (mut scene, root) = build_project("cast_alias", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("#MyAlias = number|string"), "local type alias must emit a type-alias define statement:\n{}", ir);
    assert!(ir.contains("#MyAlias>undefined"), "cast to local type alias must resolve to the alias type:\n{}", ir);
}

#[test]
fn field_initializer_closure_bodies_deferred_for_numbering() {
    let src = "class C {\n  public f: Function = (x: boolean) => () => {};\n  public g: Function = () => {};\n  m(): void {\n    const h = () => { console.log(1); };\n  }\n}\n";
    let (mut scene, root) = build_project("lazy_body", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("%AM3$%AM0$%instInit"),
        "nested field-initializer closure must be numbered after method-body closures (deferred body):\n{}",
        ir
    );
    assert!(ir.contains("%AM2$m"), "method-body closure h must be numbered %AM2:\n{}", ir);
}

#[test]
fn sibling_closure_numbering_after_nested_body() {
    let src = "function ExifUtilTest() {\n  describe(\"a\", () => {\n    it(\"x\", () => {});\n  });\n  describe(\"b\", () => {});\n}\n";
    let (mut scene, root) = build_project("sibling_closure", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("%AM2$ExifUtilTest"),
        "sibling closure after a nested-body closure must get the next number (no collision):\n{}",
        ir
    );
    assert!(ir.contains("%AM1$%AM0$ExifUtilTest"), "nested closure must be numbered %AM1:\n{}", ir);
}

#[test]
fn dynamic_import_call_lowered_to_ptrinvoke() {
    let src = "class C {\n  async m(): Promise<void> {\n    const ns = await import(\"@ohos/privacy/PermissionPopup\");\n  }\n}\n";
    let (mut scene, root) = build_project("dyn_import", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("ptrinvoke import<"), "dynamic import() must lower to ptrinvoke import:\n{}", ir);
    assert!(ir.contains("ns = await %0"), "await of the import call result:\n{}", ir);
}

#[test]
fn file_level_loader_resolves_later_declared_component() {
    let src = "export function ExtendedServicesPageLoader() {\n  ExtendedServicesPage();\n}\n@Component\nexport struct ExtendedServicesPage {\n  build() {\n    Column() {\n    }\n  }\n}\n";
    let (mut scene, root) = build_project("cv_loader", &[("main.ets", src)]);
    let ir = dump_named(&mut scene, "main.ets");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("new @") && ir.contains(": ExtendedServicesPage"),
        "loader call to a later-declared @Component struct must lower to a new expression:\n{}",
        ir
    );
    assert!(ir.contains("View.create()"), "custom view create:\n{}", ir);
}

#[test]
fn am_counter_function_type_closure_no_collision() {
    let src = "class C {\n  m(): void {\n    const f = () => {\n      let cb: (x: boolean) => void = (x: boolean) => {};\n    };\n  }\n}\n";
    let (mut scene, root) = build_project("am_counter", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("%AM1(x: boolean): void"), "bodyless function-type method must be AM1:\n{}", ir);
    assert!(ir.contains("%AM2$%AM0$m"), "closure must get AM2, not reuse function-type AM1:\n{}", ir);
}

#[test]
fn logical_or_second_blocks_forward_order() {
    let src = "class C {\n  f(list?: string[]): void {\n    if (!list || list.length === 0) {\n      return;\n    }\n    let out: string[] = [];\n    for (let x of list) {\n      if (!x || list.indexOf(x) < 0) {\n        out.push(x);\n      }\n    }\n  }\n}\n";
    let (mut scene, root) = build_project("or_order", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    let mut length_label = -1i32;
    let mut indexof_label = -1i32;
    let mut cur = -1i32;
    for line in ir.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("label")
            && let Some(num) = rest.strip_suffix(":")
            && let Ok(n) = num.parse::<i32>()
        {
            cur = n;
        }
        if t.contains(".length") && length_label < 0 {
            length_label = cur;
        }
        if t.contains("indexOf") && indexof_label < 0 {
            indexof_label = cur;
        }
    }
    assert!(length_label >= 0 && indexof_label >= 0, "both || second blocks must exist:\n{}", ir);
    assert!(
        length_label < indexof_label,
        "first || second block (length) label {} must be < second || (indexOf) label {}:\n{}",
        length_label,
        indexof_label,
        ir
    );
}

#[test]
fn sibling_ternary_groups_all_rebuilt() {
    let src = "class C {\n  m(width: number, height: number): void {\n    let widthDiff: number = width > 10 ? width / 2 : 0;\n    let heightDiff: number = height > 10 ? height / 2 : 0;\n  }\n}\n";
    let (mut scene, root) = build_project("sibling_ternary", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(!ir.contains("ConditionalOperatorIfTrue"), "all sibling ternary groups must be rebuilt (no residual markers):\n{}", ir);
    assert!(!ir.contains("ConditionalOperatorEnd"), "no residual end markers:\n{}", ir);
}

#[test]
fn default_param_guard_emitted() {
    let src = "class C {\n  m(x: number = 5): void {\n    let y = x;\n  }\n}\n";
    let (mut scene, root) = build_project("default_param", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("x == undefined"), "default param guard condition:\n{}", ir);
    assert!(ir.contains("x = 5"), "default param init assignment:\n{}", ir);
}

#[test]
fn builder_default_param_guard_linear() {
    let src = "@Component\nstruct Foo {\n  @Builder bar(x: number = 5) {\n    Text('hi')\n  }\n  build() {\n    Column() {\n    }\n  }\n}\n";
    let (mut scene, root) = build_project("builder_guard", &[("main.ets", src)]);
    let ir = dump_named(&mut scene, "main.ets");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("if x == undefined"), "builder default param guard must be emitted:\n{}", ir);
    assert!(!ir.contains("if x == undefined goto"), "builder guard must be linear (no goto):\n{}", ir);
}

#[test]
fn ternary_if_block_numbering_matches_ts() {
    let src = "class C {\n  m(a: number): void {\n    let x = a > 0 ? 1 : 2;\n    if (x > 1) {\n      a = 3;\n    }\n  }\n}\n";
    let (mut scene, root) = build_project("ternary_if_num", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("if x > 1 goto label0 label1"),
        "if-branch blocks must be numbered before conditional top (TS Set-insertion order):\n{}",
        ir
    );
}

#[test]
fn ternary_try_catch_merge_no_empty_block() {
    let src = "class C {\n  m(): string {\n    let p = '';\n    try {\n      p = 'a';\n    } catch (e) {\n      p = 'b';\n    }\n    return p != '' ? p : '';\n  }\n}\n";
    let (mut scene, root) = build_project("ternary_try", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    let lines: Vec<&str> = ir.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
    for w in lines.windows(2) {
        let a_label = w[0].starts_with("label") && w[0].ends_with(":");
        let b_label = w[1].starts_with("label") && w[1].ends_with(":");
        assert!(!(a_label && b_label), "empty block detected ({} then {}):\n{}", w[0], w[1], ir);
    }
}

#[test]
fn builder_if_logical_or_splits_per_operand() {
    let src = "@Component\nstruct Foo {\n  @State a: boolean = false;\n  @State b: boolean = false;\n  build() {\n    if (this.a || this.b) {\n      Text('x')\n    }\n  }\n}\n";
    let (mut scene, root) = build_project("builder_or", &[("main.ets", src)]);
    let ir = dump_named(&mut scene, "main.ets");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("If(||)0"), "builder if(||) must emit OR marker:\n{}", ir);
    assert!(ir.contains("IfEnd0"), "builder if(||) must emit end marker:\n{}", ir);
    assert_eq!(ir.matches("If.create").count(), 2, "builder if(a||b) must generate 2 If.create (per operand):\n{}", ir);
}

#[test]
fn foreach_callback_inherits_builder_context() {
    let src = "@Component\nstruct Foo {\n  @State arr: number[] = [1];\n  build() {\n    ForEach(this.arr, (item: number) => {\n      Text('x').opacity(item > 0 ? 1 : 0)\n    })\n  }\n}\n";
    let (mut scene, root) = build_project("foreach_builder", &[("main.ets", src)]);
    let ir = dump_named(&mut scene, "main.ets");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("If.create"), "ForEach callback ternary must use builder If.create path:\n{}", ir);
}

#[test]
fn two_phase_field_dflt_method_ac_order() {
    let src = "class C {\n  field = { a: 1 };\n  m(): void {\n    let x = { b: 2 };\n  }\n}\nlet top = { c: 3 };\n";
    let (mut scene, root) = build_project("two_phase_ac", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("%AC0$C-%instInit"), "field initializer object must take %AC0:\n{}", ir);
    assert!(ir.contains("%AC1$%dflt-%dflt"), "%dflt body object must take %AC1 before method bodies:\n{}", ir);
    assert!(ir.contains("%AC2$C-m"), "method body object must take %AC2 after %dflt:\n{}", ir);
}

#[test]
fn generic_class_this_type_is_bare() {
    let src = "class GenBox<T> {\n  m(): void {\n    let x = 1;\n  }\n}\n";
    let (mut scene, root) = build_project("gen_this", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains(": GenBox\n"), "this local type must be bare class name without generic args:\n{}", ir);
    assert!(!ir.contains(": GenBox<"), "this type and constructor return type must not carry generic args:\n{}", ir);
}

#[test]
fn cross_file_custom_view_resolves_forward_import() {
    let consumer = "import { Zzz } from './zzz';\n@Component\nstruct Aaa {\n  build() {\n    Zzz()\n  }\n}\n";
    let component = "@Component\nexport struct Zzz {\n  build() {\n  }\n}\n";
    let (mut scene, root) = build_project("cv_xfile", &[("aaa.ets", consumer), ("zzz.ets", component)]);
    let ir = dump_named(&mut scene, "aaa.ets");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("new @") && ir.contains(": Zzz"),
        "cross-file imported @Component (consumer sorts first) must lower to new:\n{}",
        ir
    );
    assert!(ir.contains("View.create()"), "custom view create:\n{}", ir);
}

#[test]
fn try_only_if_block_preserves_successor_order() {
    let src = "class C {\n  store: number = 0;\n  m(): number {\n    if (!this.store) {\n      try {\n        this.store = 1;\n      } catch (e) {\n      }\n    }\n    return this.store;\n  }\n}\n";
    let (mut scene, root) = build_project("try_prune", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("if %1 != 0 goto label1 label3"),
        "try-only then-block must be pruned in place so if true-target (try body) precedes the return/exit target:\n{}",
        ir
    );
}

#[test]
fn nested_closure_captures_module_const_when_parent_has_closures() {
    let src = "const TAG = 'x';\nfunction outer(a: number) {\n  const mid = () => {\n    console.log(a);\n    console.log(TAG);\n    const inner = () => { console.log(TAG); };\n    inner();\n  };\n  mid();\n}\n";
    let (mut scene, root) = build_project("cl_modconst", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("%AM0$outer(%closures0: [a])"), "middle closure captures outer local a but not module const TAG:\n{}", ir);
    assert!(
        ir.contains("%closures1: [TAG, console]"),
        "inner closure must capture module const TAG when middle closure has captures:\n{}",
        ir
    );
}

#[test]
fn namespace_function_named_get_is_separate_method() {
    let src = "export namespace N {\n  export function get(x: number): number {\n    return x;\n  }\n}\n";
    let (mut scene, root) = build_project("getfn", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("export get(x: number): number"),
        "function named get (contextual keyword) must be a named method not anonymous %AM:\n{}",
        ir
    );
    assert!(ir.contains("return x"), "get method must have its own body not merged into %dflt:\n{}", ir);
}

#[test]
fn imported_class_static_field_ref_stays_unresolved() {
    let main = "import { Foo } from './foo';\nclass C {\n  m(): void {\n    Foo.bar = 1;\n  }\n}\n";
    let foo = "export class Foo {\n  static bar: number = 0;\n}\n";
    let (mut scene, root) = build_project("imp_field", &[("main.ts", main), ("foo.ts", foo)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("Foo.[static]bar"), "imported class static field ref must resolve to the imported class:\n{}", ir);
}

#[test]
fn builder_state_styles_leading_dot_uses_component_root() {
    let src = "@Component\nstruct S {\n  @Builder myBuilder() {\n    ListItem() {\n    }.stateStyles({\n      focused: {\n        .borderWidth(2.5)\n      }\n    })\n  }\n  build() {\n    Column() {\n    }\n  }\n}\n";
    let (mut scene, root) = build_project("ss_builder", &[("main.ets", src)]);
    let ir = dump_named(&mut scene, "main.ets");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("ListItemInstance"),
        "stateStyles leading-dot in @Builder must use root component name ListItemInstance not CommonInstance/misparsed:\n{}",
        ir
    );
    assert!(ir.contains("borderWidth"), "stateStyles leading-dot attribute must be parsed in @Builder context:\n{}", ir);
}

#[test]
fn extend_state_styles_leading_dot_uses_extend_target_root() {
    let src = "@Extend(Button)\nfunction buttonBg() {\n  .stateStyles({\n    normal: {\n      .backgroundColor(undefined)\n    }\n  })\n}\n@Component\nstruct S {\n  build() {\n    Column() {\n    }\n  }\n}\n";
    let (mut scene, root) = build_project("ss_extend", &[("main.ets", src)]);
    let ir = dump_named(&mut scene, "main.ets");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("ButtonInstance"),
        "@Extend stateStyles leading-dot must use extend target root ButtonInstance not CommonInstance:\n{}",
        ir
    );
    assert!(ir.contains("backgroundColor"), "@Extend stateStyles leading-dot attribute must be parsed:\n{}", ir);
}

#[test]
fn for_of_try_body_prunes_value_destructuring() {
    let src = "function f(list: number[]): void {\n  for (let item of list) {\n    try {\n      item.toFixed();\n    } catch (e) {\n    }\n  }\n}\n";
    let (mut scene, root) = build_project("forof_try", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("IteratorReturnResult.done"), "for-of must still emit the done check:\n{}", ir);
    assert!(
        !ir.contains("IteratorYieldResult.value"),
        "for-of with try body must prune value destructuring with the try-entry block (TS parity):\n{}",
        ir
    );
}

#[test]
fn new_component_in_builder_keeps_args_out_of_class_name() {
    let src = "@Component\nstruct S {\n  build() {\n    Column() {\n    }.clip(new Circle({ width: '100%', height: '100%' }))\n  }\n}\n";
    let (mut scene, root) = build_project("new_circle", &[("main.ets", src)]);
    let ir = dump_named(&mut scene, "main.ets");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("new @%unk/%unk: Circle"), "new Circle class name must be bare Circle, not the full call text:\n{}", ir);
    assert!(!ir.contains("Circle({"), "component args must not be swallowed into the class name:\n{}", ir);
    assert!(ir.contains("Circle.constructor()"), "new Circle must lower a constructor invoke with the object arg:\n{}", ir);
}

#[test]
fn top_level_arrow_does_not_capture_module_const() {
    let src = "const TAG = 'x';\nexport const getTag = (): string => TAG;\n";
    let (mut scene, root) = build_project("tl_arrow", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(!ir.contains("%closures"), "top-level arrow is outermost and must not capture module const as closure:\n{}", ir);
    assert!(ir.contains("return TAG"), "top-level arrow body must reference the module const directly:\n{}", ir);
}

#[test]
fn instance_method_bodies_build_before_static() {
    let src = "class C {\n  static sm() { return { a: 1 }; }\n  im() { return { b: 2 }; }\n}\n";
    let (mut scene, root) = build_project("inst_first", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("%AC0$C-im"),
        "instance method object literal must get the lower anonymous class number (instance bodies build before static):\n{}",
        ir
    );
    assert!(ir.contains("%AC1$C-sm"), "static method object literal must get the higher anonymous class number:\n{}", ir);
}

#[test]
fn dflt_body_builds_before_top_level_function_bodies() {
    let src = "function makeObj() { return { a: 1 }; }\nconst topObj = { b: 2 };\n";
    let (mut scene, root) = build_project("dflt_first", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("%AC0$%dflt-%dflt"),
        "top-level const object in %dflt body must get the lower anonymous class number (%dflt builds before top-level function bodies):\n{}",
        ir
    );
    assert!(ir.contains("%AC1$%dflt-makeObj"), "top-level function object must get the higher anonymous class number:\n{}", ir);
}

#[test]
fn class_method_nested_arrows_register_inner_before_outer() {
    let src = "class C {\n  m() {\n    [1].filter(a => [2].find(b => b === a));\n  }\n}\n";
    let (mut scene, root) = build_project("nested_order", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    let inner = ir.find("\n  %AM1$%AM0$m").expect("inner nested method must be present");
    let outer = ir.find("\n  %AM0$m").expect("outer nested method must be present");
    assert!(inner < outer, "class-method nested arrows on the same line must register inner before outer (post-order):\n{}", ir);
}

#[test]
fn object_literal_nested_classes_register_outer_before_inner() {
    let src = "class C {\n  m() {\n    const o = { width: { top: { value: 3 } } };\n  }\n}\n";
    let (mut scene, root) = build_project("obj_order", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    let ac0 = ir.find("object %AC0").expect("outer object class must be present");
    let ac1 = ir.find("object %AC1").expect("middle object class must be present");
    let ac2 = ir.find("object %AC2").expect("inner object class must be present");
    assert!(ac0 < ac1 && ac1 < ac2, "object literal nested classes on the same line must register outer before inner:\n{}", ir);
}

#[test]
fn dflt_fallback_line_uses_last_expression_stmt() {
    let src = "exports.f = (a: unknown) => a;\nexports.z = console.log;\n";
    let (mut scene, root) = build_project("dflt_fallback", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    let am0 = ir.find("\n  %AM0(").expect("top-level arrow must be present");
    let dflt = ir.find("\n  %dflt()").expect("default method must be present");
    assert!(
        am0 < dflt,
        "%dflt fallback line must come from the last expression stmt so the earlier-line arrow prints first:\n{}",
        ir
    );
}

#[test]
fn loop_catch_tail_targets_increment_block() {
    let src = "function f(n: number) {\n  for (let i = 0; i < n; i++) {\n    if (i === 0) {\n      continue;\n    }\n    try {\n      n = i;\n    } catch (e) {\n      n = 0;\n    }\n  }\n}\n";
    let (mut scene, root) = build_project("catch_tail", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    let catch_pos = ir.find("caughtexception").expect("catch block must be present");
    let tail = &ir[catch_pos..];
    let goto_pos = tail.find("goto label").expect("catch tail must end with goto");
    let num: String = tail[goto_pos + "goto label".len()..].chars().take_while(|c| c.is_ascii_digit()).collect();
    let target = format!("label{}:", num);
    let target_pos = ir.find(&target).expect("goto target label must be defined");
    let window = &ir[target_pos..(target_pos + 120).min(ir.len())];
    assert!(window.contains("i = i + 1"), "loop catch tail must target the increment block, not the condition block:\n{}", ir);
}

#[test]
fn parenthesized_arrow_object_property() {
    let src = "const o = { onFinish: (() => {}) };\n";
    let (mut scene, root) = build_project("paren_arrow", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("onFinish"), "object property onFinish must be present:\n{}", ir);
    assert!(!ir.contains("(: unknown)"), "parenthesized arrow must not produce a malformed empty-name parameter:\n{}", ir);
}

#[test]
fn field_init_function_type_method_synced() {
    let src = "class C {\n  private taskMap = new Map<string, (() => void)[]>();\n}\n";
    let (mut scene, root) = build_project("field_init_ft", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("%AM0(): void"), "field-initializer FunctionType method must be synced into the class:\n{}", ir);
}

#[test]
fn call_type_argument_function_type_method() {
    let src = "class C {\n  m() {\n    g<(prop: unknown) => void>();\n  }\n}\n";
    let (mut scene, root) = build_project("call_typearg", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("(prop: UnknownKeyword): void"),
        "call type-argument FunctionType must build a synthetic method declaration:\n{}",
        ir
    );
}

#[test]
fn barrel_local_reexport_resolves_custom_view() {
    let picker = "@Component\nexport default struct Picker {\n  build() {}\n}\n";
    let index = "import Picker from './Picker';\nexport { Picker };\n";
    let main = "import { Picker as P } from './index';\nexport class Main {\n  m() {\n    P({})\n  }\n}\n";
    let (mut scene, root) = build_project("barrel_reexport", &[("Picker.ets", picker), ("index.ets", index), ("main.ets", main)]);
    let ir = dump_named(&mut scene, "main.ets");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("View.create"), "barrel local re-export alias must resolve to a custom view call:\n{}", ir);
}

#[test]
fn explicit_ctor_super_resolves_parent_default_ctor() {
    let src = "class Child extends Base {\n  constructor() {\n    super();\n  }\n}\nclass Base {\n  x: number = 0;\n}\n";
    let (mut scene, root) = build_project("explicit_super_ctor", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(!ir.contains("%unk.super()"), "explicit constructor super() must resolve to the parent default constructor:\n{}", ir);
}

#[test]
fn nested_function_declaration_builds_method() {
    let src = "class C {\n  m() {\n    function inner() {\n      return;\n    }\n    inner();\n  }\n}\n";
    let (mut scene, root) = build_project("nested_fn", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("%inner$m"), "nested function declaration must build a method named %inner$m:\n{}", ir);
}

#[test]
fn nested_class_declaration_builds_class() {
    let src = "class C {\n  m() {\n    class Inner {\n      x: number = 0;\n    }\n    new Inner();\n  }\n}\n";
    let (mut scene, root) = build_project("nested_cls", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("Inner$C-m"), "nested class declaration must build a class named Inner$C-m:\n{}", ir);
}

#[test]
fn class_expression_builds_anonymous_class() {
    let src = "const myClass = class {\n  name: string;\n  sayHello(): void {}\n};\n";
    let (mut scene, root) = build_project("class_expr", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("class %AC0"), "class expression must lower to an anonymous class:\n{}", ir);
    assert!(ir.contains("myClass ="), "class expression must assign a local:\n{}", ir);
}

#[test]
fn export_default_new_builds_stmts() {
    let src = "class X {\n  y: number = 1;\n}\nexport default new X();\n";
    let (mut scene, root) = build_project("export_dflt_new", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("default ="), "export default new X() must produce a default assignment in %dflt:\n{}", ir);
    assert!(ir.contains("new @") && ir.contains(": X"), "export default new X() must produce a new expression:\n{}", ir);
}

#[test]
fn custom_view_trailing_builder_body() {
    let src = "@Component\nstruct Parent {\n  build() {\n    Column() {\n      Child() {\n        Text('inner')\n      }\n    }\n  }\n}\n\n@Component\nstruct Child {\n  build() {\n    Text('child')\n  }\n}\n";
    let (mut scene, root) = build_project("builder_body", &[("main.ets", src)]);
    let ir = dump_named(&mut scene, "main.ets");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("$build"), "custom view trailing body must build a %AMn$build method:\n{}", ir);
    let create_line = ir.lines().find(|l| l.contains("View.create()")).unwrap_or("");
    let args_part = create_line.split(">(").nth(1).unwrap_or("");
    assert!(args_part.contains(','), "View.create must have 2 args (instance + builder method):\n{}", create_line);
}

#[test]
fn element_access_callee_instanceinvoke() {
    let src = "class C {\n  handlers: Function[] = [];\n  run(event: string) {\n    for (let i = 0; i < this.handlers.length; i++) {\n      this.handlers[i](event);\n    }\n  }\n}\n";
    let (mut scene, root) = build_project("elem_access", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("instanceinvoke"), "element-access callee must produce instanceinvoke:\n{}", ir);
    assert!(!ir.contains("ptrinvoke"), "element-access callee must NOT produce ptrinvoke:\n{}", ir);
}

#[test]
fn closure_name_chain_call_site() {
    let src = "class C {\n  outer(x: string) {\n    let fn: (s: string) => boolean = (s: string): boolean => {\n      return x === s;\n    };\n    fn('test');\n  }\n}\n";
    let (mut scene, root) = build_project("closure_namechain", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("%closures0"), "closure call-site must have %closures0 arg after name-chain matching:\n{}", ir);
    assert!(!ir.contains("%unk.fn()"), "closure call-site must resolve nested method signature (not unclear):\n{}", ir);
}

#[test]
fn definite_assignment_exclamation_flag() {
    let src = "class Foo<T> {\n  private data!: T;\n  private opt?: T;\n}\n";
    let (mut scene, root) = build_project("excl_flag", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("data!: T"), "definite assignment must print `!`:\n{}", ir);
    assert!(ir.contains("opt?: T"), "optional must print `?`:\n{}", ir);
    assert!(!ir.contains("data?: T"), "definite assignment must not print `?`:\n{}", ir);
}

#[test]
fn statement_position_dynamic_import() {
    let src = "class C {\n  m() {\n    import('./mod').then((ns) => { console.log(ns); });\n  }\n}\n";
    let (mut scene, root) = build_project("stmt_import", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("ptrinvoke import<"), "statement-position import() must produce ptrinvoke import:\n{}", ir);
    assert!(!ir.contains("instanceinvoke .<"), "dynamic import .then must have a non-empty receiver:\n{}", ir);
}

#[test]
fn type_identifier_assignment_not_alias() {
    let src = "class C {\n  m() {\n    let type = 'system';\n    type = 'other';\n    this.set(type);\n  }\n}\n";
    let (mut scene, root) = build_project("type_ident", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("type = 'other'"), "`type` as variable name must produce an assignment:\n{}", ir);
    assert!(!ir.contains("= ThisType"), "`type = ...` must not be parsed as a type alias:\n{}", ir);
}

#[test]
fn named_tuple_member_resolves_underlying_type() {
    let src = "type T = [a: string, b?: number];\n";
    let (mut scene, root) = build_project("named_tuple", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("#T = [string, number]"), "named tuple members must resolve to underlying types:\n{}", ir);
    assert!(!ir.contains("[Unknown"), "named tuple must not produce capital Unknown placeholder:\n{}", ir);
}

#[test]
fn constructor_type_resolves_unknown() {
    let src = "type Ctor = new () => void;\n";
    let (mut scene, root) = build_project("ctor_type", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("#Ctor = unknown"), "constructor type must resolve to lowercase unknown:\n{}", ir);
    assert!(!ir.contains("#Ctor = Unknown"), "constructor type must not produce capital Unknown:\n{}", ir);
}

#[test]
fn export_default_abstract_class_modifiers() {
    let src = "class Base {}\nexport default abstract class C extends Base {\n  x: number = 0;\n}\n";
    let (mut scene, root) = build_project("dflt_abstract", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("export abstract default class C extends Base"),
        "export default abstract class must keep all modifiers:\n{}",
        ir
    );
    assert!(!ir.contains("export {abstract as default}"), "abstract must not be parsed as an export-assignment identifier:\n{}", ir);
}

#[test]
fn import_type_alias_rhs_prints_import_expr() {
    let src = "declare type D = import('../api/mod').Desc;\ndeclare type C = import('../api/drawing').default.ColorFilter;\n";
    let (mut scene, root) = build_project("import_type", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("#D = import('../api/mod').Desc"), "import type alias must print import('...').qualifier:\n{}", ir);
    assert!(
        ir.contains("#C = import('../api/drawing').default.ColorFilter"),
        "qualified import type must print full qualifier:\n{}",
        ir
    );
    assert!(!ir.contains("#D = Unknown"), "import type must not produce capital Unknown:\n{}", ir);
}

#[test]
fn dotted_super_resolves_namespace_class() {
    let mod_src = "declare namespace rpc {\n  class RemoteObject {\n    constructor(descriptor: string);\n  }\n}\nexport default rpc;\n";
    let main_src = "import rpc from './mod';\nexport class Stub extends rpc.RemoteObject {\n  constructor(descriptor: string) {\n    super(descriptor);\n  }\n}\n";
    let (mut scene, root) = build_project("dotted_super", &[("main.ts", main_src), ("mod.ts", mod_src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("rpc.RemoteObject.constructor(string)>(descriptor)"),
        "dotted super must resolve to the namespace class constructor:\n{}",
        ir
    );
    assert!(!ir.contains("%unk.super()"), "dotted super must not degrade to unclear super:\n{}", ir);
}

#[test]
fn new_expr_object_keyword_in_union_resolves_unknown() {
    let src = "class C {\n  private static appStorages = new Map<string, object | null>();\n}\n";
    let (mut scene, root) = build_project("objkw_union", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("Map<string,unknown|null>"), "object keyword in new-expr union type arg must resolve to unknown:\n{}", ir);
    assert!(!ir.contains("Map<string,object|null>"), "object keyword must not stay as object in the resolveTypeNode path:\n{}", ir);
}

#[test]
fn type_alias_object_keyword_resolves_unknown() {
    let src = "declare class Resource {}\nexport type T = Resource | object | string;\n";
    let (mut scene, root) = build_project("alias_objkw", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("unknown|string"), "alias object keyword must resolve to unknown:\n{}", ir);
    assert!(!ir.contains("object|string"), "alias must not keep object keyword as object:\n{}", ir);
}

#[test]
fn object_literal_field_type_from_materialized_array_element() {
    let src = "class MediaItem { uri: string = ''; }\nclass C {\n  private thumbnails: MediaItem[] = [];\n  getRawData(index: number): object {\n    return { data: this.thumbnails[index], pos: index };\n  }\n}\n";
    let (mut scene, root) = build_project("arrayref_field", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        ir.contains("data: @") && ir.contains("/main.ts: MediaItem"),
        "object literal field from array element access must carry the element type (resolved MediaItem, as TS):\n{}",
        ir
    );
}

#[test]
fn object_literal_field_type_from_instanceof() {
    let src = "class Manager {}\nclass TrashManager extends Manager {}\nclass C {\n  private appBarManager: Manager = new Manager();\n  build(): object {\n    return { isSupportTrashMsg: this.appBarManager instanceof TrashManager };\n  }\n}\n";
    let (mut scene, root) = build_project("instanceof_field", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("isSupportTrashMsg: boolean"), "object literal field from instanceof must carry boolean type:\n{}", ir);
}

#[test]
fn generic_arrow_static_field_initializer() {
    let src = "export class PromiseUtil {\n  public static withResolvers = <T>() => {\n    let resolve: (data: T) => void = (data: T) => {};\n    return { resolve };\n  };\n}\n";
    let (mut scene, root) = build_project("generic_arrow", &[("main.ts", src)]);
    let ir = dump_named(&mut scene, "main.ts");
    let _ = std::fs::remove_dir_all(&root);
    assert!(ir.contains("%statInit<T>"), "generic arrow static field must build a %statInit<T> method:\n{}", ir);
    assert!(ir.contains("static withResolvers:"), "generic arrow static field must carry a method type:\n{}", ir);
}
