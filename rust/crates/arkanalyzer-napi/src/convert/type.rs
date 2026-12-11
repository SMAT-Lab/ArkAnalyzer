use arkanalyzer::{Scene, TypeData, type_to_string};
use napi_derive::napi;

#[napi(object)]
pub struct TypeDto {
    pub id: u32,
    pub kind: String,
    pub text: String,
    pub name: String,
    pub class_sig_id: Option<i32>,
    pub element_type_id: Option<u32>,
    pub dimensions: Option<u32>,
    pub declaring_project: Option<String>,
    pub declaring_file: Option<String>,
}

fn kind_name(data: &TypeData) -> &'static str {
    match data {
        TypeData::Any => "AnyType",
        TypeData::Unknown => "UnknownType",
        TypeData::Boolean => "BooleanType",
        TypeData::Number => "NumberType",
        TypeData::BigInt => "BigIntType",
        TypeData::String => "StringType",
        TypeData::Null => "NullType",
        TypeData::Undefined => "UndefinedType",
        TypeData::Void => "VoidType",
        TypeData::Never => "NeverType",
        TypeData::Literal { .. } => "LiteralType",
        TypeData::UnclearReference { .. } => "UnclearReferenceType",
        TypeData::Union { .. } => "UnionType",
        TypeData::Intersection { .. } => "IntersectionType",
        TypeData::Class { .. } => "ClassType",
        TypeData::Array { .. } => "ArrayType",
        TypeData::Tuple { .. } => "TupleType",
        TypeData::Function { .. } => "FunctionType",
        TypeData::Closure { .. } => "ClosureType",
        TypeData::Generic { .. } => "GenericType",
        TypeData::AliasType { .. } => "AliasType",
        TypeData::TypeQuery { .. } => "TypeQueryType",
        TypeData::Keyof { .. } => "KeyofType",
        TypeData::LexicalEnv { .. } => "LexicalEnvType",
    }
}

pub fn class_name_of(scene: &Scene, class_sig_id: i32) -> String {
    if class_sig_id < 0 {
        return String::new();
    }
    scene
        .registry
        .class_sig_canonicalizer
        .get(class_sig_id as usize)
        .map(|signature| signature.class_name.clone())
        .unwrap_or_default()
}

pub fn type_dto(scene: &Scene, type_id: u32) -> TypeDto {
    let Some(data) = scene.registry.type_canonicalizer.get(type_id) else {
        return TypeDto {
            id: type_id,
            kind: "UnknownType".to_string(),
            text: type_to_string(&scene.registry, type_id),
            name: String::new(),
            class_sig_id: None,
            element_type_id: None,
            dimensions: None,
            declaring_project: None,
            declaring_file: None,
        };
    };
    let (name, class_sig_id, element_type_id, dimensions) = match &data {
        TypeData::Class { class_sig_id, .. } => (class_name_of(scene, *class_sig_id), Some(*class_sig_id), None, None),
        TypeData::UnclearReference { name, .. } => (name.clone(), None, None, None),
        TypeData::Generic { name, .. } => (name.clone(), None, None, None),
        TypeData::AliasType { alias_name, .. } => (alias_name.clone(), None, None, None),
        TypeData::Array { base_type_id, dimension, .. } => (String::new(), None, Some(*base_type_id), Some(*dimension)),
        _ => (String::new(), None, None, None),
    };
    let (declaring_project, declaring_file) = class_location(scene, class_sig_id);
    TypeDto {
        declaring_project,
        declaring_file,
        id: type_id,
        kind: kind_name(&data).to_string(),
        text: type_to_string(&scene.registry, type_id),
        name,
        class_sig_id,
        element_type_id,
        dimensions,
    }
}

fn class_location(scene: &Scene, class_sig_id: Option<i32>) -> (Option<String>, Option<String>) {
    let Some(class_sig_id) = class_sig_id else {
        return (None, None);
    };
    if class_sig_id < 0 {
        return (None, None);
    }
    let Some(class_signature) = scene.registry.class_sig_canonicalizer.get(class_sig_id as usize) else {
        return (None, None);
    };
    let project = scene
        .registry
        .file_sig_canonicalizer
        .get(class_signature.declaring_file_sig_id.max(0) as usize)
        .map(|file| file.project_name.clone());
    let file = scene
        .registry
        .file_sig_canonicalizer
        .get(class_signature.declaring_file_sig_id.max(0) as usize)
        .map(|file| file.file_name.clone());
    (project, file)
}
