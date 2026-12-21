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

use crate::model::ark_signature::{ClassSignature, FieldSignature, MethodSignature, MethodSubSignature};
use std::collections::{HashMap, HashSet};

pub const COMPONENT_CUSTOMVIEW: &str = "View";
pub const COMPONENT_REPEAT: &str = "Repeat";
pub const COMPONENT_IF: &str = "If";
pub const COMPONENT_CREATE_FUNCTION: &str = "create";
pub const COMPONENT_POP_FUNCTION: &str = "pop";
pub const COMPONENT_BRANCH_FUNCTION: &str = "branch";

pub const DEFAULT_COMPONENTS: &[&str] = &[
    "AbilityComponent",
    "AlphabetIndexer",
    "Animator",
    "Badge",
    "Blank",
    "Button",
    "Calendar",
    "CalendarPicker",
    "Camera",
    "Canvas",
    "Checkbox",
    "CheckboxGroup",
    "Circle",
    "ColorPicker",
    "ColorPickerDialog",
    "Column",
    "ColumnSplit",
    "ContentSlot",
    "Counter",
    "DataPanel",
    "DatePicker",
    "Divider",
    "EffectComponent",
    "Ellipse",
    "EmbeddedComponent",
    "Flex",
    "FolderStack",
    "FormComponent",
    "FormLink",
    "Gauge",
    "GeometryView",
    "Grid",
    "GridItem",
    "GridContainer",
    "Hyperlink",
    "Image",
    "ImageAnimator",
    "Line",
    "List",
    "ListItem",
    "ListItemGroup",
    "LoadingProgress",
    "Marquee",
    "MediaCachedImage",
    "Menu",
    "MenuItem",
    "MenuItemGroup",
    "MovingPhotoView",
    "NavDestination",
    "NavRouter",
    "Navigation",
    "Navigator",
    "NodeContainer",
    "Option",
    "PageTransitionEnter",
    "PageTransitionExit",
    "Panel",
    "Particle",
    "Path",
    "PatternLock",
    "Piece",
    "PluginComponent",
    "Polygon",
    "Polyline",
    "Progress",
    "QRCode",
    "Radio",
    "Rating",
    "Rect",
    "Refresh",
    "RelativeContainer",
    "RemoteWindow",
    "RootScene",
    "Row",
    "RowSplit",
    "RichText",
    "Screen",
    "Scroll",
    "ScrollBar",
    "Search",
    "Section",
    "Select",
    "Shape",
    "Sheet",
    "SideBarContainer",
    "Slider",
    "Span",
    "Stack",
    "Stepper",
    "StepperItem",
    "Swiper",
    "SymbolGlyph",
    "SymbolSpan",
    "TabContent",
    "Tabs",
    "Text",
    "TextPicker",
    "TextClock",
    "TextArea",
    "TextInput",
    "TextTimer",
    "TimePicker",
    "Toggle",
    "Video",
    "Web",
    "WindowScene",
    "WithTheme",
    "XComponent",
    "GridRow",
    "GridCol",
    "WaterFlow",
    "FlowItem",
    "ImageSpan",
    "LocationButton",
    "PasteButton",
    "SaveButton",
    "UIExtensionComponent",
    "IsolatedComponent",
    "RichEditor",
    "Component3D",
    "ContainerSpan",
];

#[doc(alias = "isEtsSystemComponent")]
pub fn is_ets_system_component(name: &str) -> bool {
    DEFAULT_COMPONENTS.contains(&name) || name == "ForEach" || name == "LazyForEach"
}

const CACHEABLE_COMPONENT_STUBS: [&str; 3] = [COMPONENT_CUSTOMVIEW, COMPONENT_IF, COMPONENT_REPEAT];

#[derive(Default)]
pub struct ArkSignatureBuilder {
    pub component_stub_cache: HashMap<String, ClassSignature>,
    pub system_components: HashSet<String>,
}

impl ArkSignatureBuilder {
    pub fn new(system_components: HashSet<String>) -> Self {
        Self {
            component_stub_cache: HashMap::new(),
            system_components,
        }
    }

    #[doc(alias = "buildMethodSubSignatureFromMethodName")]
    pub fn build_method_sub_signature_from_method_name(method_name: &str, static_flag: bool) -> MethodSubSignature {
        MethodSubSignature::new(method_name, Vec::new(), 0, static_flag)
    }

    #[doc(alias = "buildMethodSignatureFromMethodName")]
    pub fn build_method_signature_from_method_name(method_name: &str, static_flag: bool) -> MethodSignature {
        MethodSignature::new(0, Self::build_method_sub_signature_from_method_name(method_name, static_flag), None)
    }

    #[doc(alias = "buildMethodSignatureFromClassNameAndMethodName")]
    pub fn build_method_signature_from_class_name_and_method_name(&mut self, reg: &mut crate::registry::Registry, class_name: &str, method_name: &str, static_flag: bool) -> MethodSignature {
        let class_sig = self.build_class_signature_from_class_name(class_name);
        let sub = Self::build_method_sub_signature_from_method_name(method_name, static_flag);
        let (decl_id, temp_id) = reg.route_class_signature(&class_sig);
        MethodSignature::new(decl_id, sub, temp_id)
    }

    #[doc(alias = "buildClassSignatureFromClassName")]
    pub fn build_class_signature_from_class_name(&mut self, class_name: &str) -> ClassSignature {
        if self.system_components.contains(class_name) || CACHEABLE_COMPONENT_STUBS.contains(&class_name) {
            if let Some(cached) = self.component_stub_cache.get(class_name) {
                return cached.clone();
            }
            let sig = ClassSignature::new(class_name, 0, None);
            self.component_stub_cache.insert(class_name.to_string(), sig.clone());
            return sig;
        }
        ClassSignature::new(class_name, 0, None)
    }

    #[doc(alias = "buildFieldSignatureFromFieldName")]
    pub fn build_field_signature_from_field_name(field_name: &str, static_flag: bool) -> FieldSignature {
        FieldSignature::new_class(field_name, 0, 0, static_flag, None)
    }

    pub fn clear_component_stub_cache(&mut self) {
        self.component_stub_cache.clear();
    }
}
