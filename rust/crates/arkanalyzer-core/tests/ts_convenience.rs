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

use arkanalyzer_core::base::ir::LocalData;
use arkanalyzer_core::base::ir::StmtKind;
use arkanalyzer_core::base::ir::ValueData;
use arkanalyzer_core::base::r#type::TypeData;
use arkanalyzer_core::graph::cfg::BasicBlock;
use arkanalyzer_core::graph::cfg::Cfg;
use arkanalyzer_core::model::ark_base_model::modifier_type;
use arkanalyzer_core::model::ark_body::ArkBody;
use arkanalyzer_core::model::ark_body::LocalMap;
use arkanalyzer_core::model::ark_class::ArkClass;
use arkanalyzer_core::model::ark_field::ArkField;
use arkanalyzer_core::model::ark_method::ArkMethod;
use arkanalyzer_core::model::ark_signature::ClassSignature;
use arkanalyzer_core::model::ark_signature::FieldSignature;
use arkanalyzer_core::model::ark_signature::MethodSignature;
use arkanalyzer_core::model::ark_signature::MethodSubSignature;
use arkanalyzer_core::registry::Registry;
use arkanalyzer_core::scene::Scene;

fn method_sig(reg: &Registry, class_id: i32, name: &str, static_flag: bool) -> MethodSignature {
    MethodSignature::new(class_id, MethodSubSignature::new(name, Vec::new(), reg.unknown_type_id(), static_flag), None)
}

#[test]
fn method_return_type_and_flag_wrappers() {
    let mut reg = Registry::new();
    let ret_id = reg.number_type_id();
    let mut method = ArkMethod::new(1);
    method.set_implementation_signature(&mut reg, MethodSignature::new(1, MethodSubSignature::new("foo", Vec::new(), ret_id, false), None));
    assert!(matches!(method.get_return_type(&reg), Some(TypeData::Number)));
    assert!(method.get_return_type(&reg).is_some());
    assert!(!method.is_generics_method());
    method.set_generic_type_ids(Some(vec![ret_id]));
    assert!(method.is_generics_method());
    assert!(!method.is_public());
    method.set_modifiers(modifier_type::PUBLIC);
    assert!(method.is_public());
}

#[test]
fn method_name_flag_wrappers() {
    let mut reg = Registry::new();
    for (name, is_default, is_anonymous) in [("foo", false, false), ("%dflt", true, false), ("%AM0", false, true)] {
        let mut method = ArkMethod::new(1);
        let sig = method_sig(&reg, 1, name, false);
        method.set_implementation_signature(&mut reg, sig);
        assert_eq!(method.is_default_ark_method(&reg), is_default, "{name}");
        assert_eq!(method.is_anonymous_method(&reg), is_anonymous, "{name}");
    }
}

#[test]
fn field_get_type_returns_canonical_type_data() {
    let mut reg = Registry::new();
    let tid = reg.number_type_id();
    let sig = FieldSignature::new_namespace("f", 1, tid, false);
    let field_sig_id = reg.field_sig_canonicalizer.get_or_create_id(&sig);
    let field = ArkField {
        field_sig_id: field_sig_id as i32,
        ..Default::default()
    };
    assert!(matches!(field.get_type(&reg), Some(TypeData::Number)));
}

#[test]
fn class_anonymous_flag_and_name_queries() {
    let mut reg = Registry::new();
    let mut cls = ArkClass::new(1, None);
    cls.set_signature(&mut reg, &ClassSignature::new("%AC0", 1, None));
    assert!(cls.is_anonymous_class(&reg));
    let mut normal = ArkClass::new(1, None);
    normal.set_signature(&mut reg, &ClassSignature::new("Foo", 1, None));
    assert!(!normal.is_anonymous_class(&reg));

    let cid = normal.get_class_sig_id();
    let mut instance = ArkMethod::new(cid);
    let impl_sig = method_sig(&reg, cid, "foo", false);
    instance.set_implementation_signature(&mut reg, impl_sig);
    normal.add_method(&mut reg, &instance);
    let mut stat = ArkMethod::new(cid);
    stat.set_modifiers(modifier_type::STATIC);
    let stat_sig = method_sig(&reg, cid, "foo", true);
    stat.set_implementation_signature(&mut reg, stat_sig);
    normal.add_method(&mut reg, &stat);

    assert_eq!(normal.get_methods_with_name(&reg, "foo").len(), 1);
    assert_eq!(normal.get_static_methods_with_name(&reg, "foo").len(), 1);
    assert_eq!(normal.get_all_methods_with_name(&reg, "foo").len(), 2);
    assert!(normal.get_methods_with_name(&reg, "nope").is_empty());
    assert!(!normal.has_implemented_interface("IFoo"));
}

#[test]
fn method_ir_helpers_read_the_cfg() {
    let mut scene = Scene::new();
    let param_ref = scene.ir_arena.add_value(ValueData::ParameterRef { index: 0, param_type_id: 0 });
    let this_ref = scene.ir_arena.add_value(ValueData::ThisRef { type_id: 0 });
    let local_param = scene.ir_arena.add_value(ValueData::Local(LocalData::new(0, 0)));
    let local_this = scene.ir_arena.add_value(ValueData::Local(LocalData::new(1, 0)));
    let assign_param = scene.ir_arena.add_stmt(StmtKind::Assign { left: local_param, right: param_ref });
    let assign_this = scene.ir_arena.add_stmt(StmtKind::Assign { left: local_this, right: this_ref });
    let ret_stmt = scene.ir_arena.add_stmt(StmtKind::Return { op: local_param });
    let ret_void = scene.ir_arena.add_stmt(StmtKind::ReturnVoid);

    let mut cfg = Cfg::new();
    let block = cfg.add_block(&mut scene.ir_arena, BasicBlock::new());
    for stmt in [assign_param, assign_this, ret_stmt, ret_void] {
        cfg.add_stmt(&mut scene.ir_arena, block, stmt);
    }
    scene.cfgs.push(cfg);
    let mut method = ArkMethod::default();
    method.set_body(ArkBody::new(LocalMap::new(), 0));

    assert_eq!(method.get_parameter_refs(&scene), vec![param_ref]);
    assert_eq!(method.get_this_instance(&scene), Some(local_this));
    assert_eq!(method.get_return_values(&scene), vec![local_param]);
    assert_eq!(method.get_return_stmt(&scene), vec![ret_stmt]);
    assert_eq!(method.get_return_void_stmt(&scene), vec![ret_void]);
}

#[test]
fn method_ir_helpers_are_empty_without_a_body() {
    let scene = Scene::new();
    let method = ArkMethod::default();
    assert!(method.get_parameter_refs(&scene).is_empty());
    assert_eq!(method.get_this_instance(&scene), None);
    assert!(method.get_return_values(&scene).is_empty());
    assert!(method.get_return_stmt(&scene).is_empty());
    assert!(method.get_return_void_stmt(&scene).is_empty());
}
