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

use crate::graph::cfg::Cfg;
use crate::model::ark_body::ArkBody;
use crate::model::ark_class::ArkClass;
use crate::model::ark_method::ArkMethod;
use crate::registry::Registry;

pub fn wire_nested_into_class(reg: &mut Registry, cfgs: &mut Vec<Cfg>, cls: &mut ArkClass, nested: Vec<(ArkMethod, Cfg)>, nested_classes: Vec<(ArkClass, Vec<Cfg>)>) {
    for (mut nm, ncfg) in nested {
        let ncfg_id = cfgs.len() as u32;
        cfgs.push(ncfg);
        if let Some(body) = nm.get_body() {
            let new_body = ArkBody::new(body.get_locals().clone(), ncfg_id);
            nm.set_body(new_body);
        }
        cls.add_method(reg, &nm);
    }
    for (anon, anon_cfgs) in nested_classes {
        let base = cfgs.len() as u32;
        let local_span = anon_cfgs.len() as u32;
        for acfg in anon_cfgs {
            cfgs.push(acfg);
        }
        for mut am in anon.get_methods(reg, true) {
            rewire_nested_method(reg, &mut am, base, local_span);
        }
        reg.register_class(anon.get_class_sig_id(), anon.clone());
        if !wire_namespace_class(reg, &anon) {
            wire_file_class(reg, &anon);
        }
    }
}

fn rewire_nested_method(reg: &mut Registry, am: &mut ArkMethod, base: u32, local_span: u32) {
    let Some(body) = am.get_body() else {
        return;
    };
    let Some(old_cfg) = body.get_cfg() else {
        return;
    };
    let mut new_body = body.clone();
    // Nested classes can be wired more than once; ids that already sit outside the
    // class-local cfg span are absolute and must not be offset a second time.
    let absolute = if old_cfg < local_span { base + old_cfg } else { old_cfg };
    new_body.set_cfg(absolute);
    am.set_body(new_body);
    if let Some(id) = am.get_method_sig_id() {
        reg.method_sig_canonicalizer.set_model(id as usize, am.clone());
    }
}

fn wire_namespace_class(reg: &mut Registry, anon: &ArkClass) -> bool {
    let Some(ns_id) = anon.get_declaring_namespace_sig_id() else {
        return false;
    };
    if ns_id < 0 {
        return false;
    }
    if let Some(mut ns) = reg.namespace_sig_canonicalizer.get_model(ns_id as usize).cloned() {
        ns.add_ark_class(anon);
        reg.register_namespace(ns_id, ns);
    } else if anon.get_class_sig_id() >= 0 {
        reg.pending_ns_class_ids.entry(ns_id).or_default().push(anon.get_class_sig_id() as u32);
    }
    true
}

fn wire_file_class(reg: &mut Registry, anon: &ArkClass) {
    let file_id = anon.get_declaring_file_id();
    if file_id < 0 {
        return;
    }
    let Some(mut file) = reg.file_sig_canonicalizer.get_model(file_id as usize).cloned() else {
        return;
    };
    file.add_ark_class(anon);
    reg.register_file(file_id, file);
    reg.record_file_class_add(file_id, anon.get_class_sig_id());
}
