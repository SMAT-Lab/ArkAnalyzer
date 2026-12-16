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

    pub fn build_method_sub_signature_from_method_name(method_name: &str, static_flag: bool) -> MethodSubSignature {
        MethodSubSignature::new(method_name, Vec::new(), 0, static_flag)
    }

    pub fn build_method_signature_from_method_name(method_name: &str, static_flag: bool) -> MethodSignature {
        MethodSignature::new(0, Self::build_method_sub_signature_from_method_name(method_name, static_flag), None)
    }

    pub fn build_method_signature_from_class_name_and_method_name(&mut self, reg: &mut crate::common::registry::Registry, class_name: &str, method_name: &str, static_flag: bool) -> MethodSignature {
        let class_sig = self.build_class_signature_from_class_name(class_name);
        let sub = Self::build_method_sub_signature_from_method_name(method_name, static_flag);
        let (decl_id, temp_id) = reg.route_class_signature(&class_sig);
        MethodSignature::new(decl_id, sub, temp_id)
    }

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

    pub fn build_field_signature_from_field_name(field_name: &str, static_flag: bool) -> FieldSignature {
        FieldSignature::new_class(field_name, 0, 0, static_flag, None)
    }

    pub fn clear_component_stub_cache(&mut self) {
        self.component_stub_cache.clear();
    }
}
