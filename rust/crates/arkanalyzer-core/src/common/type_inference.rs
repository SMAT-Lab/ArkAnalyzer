use crate::base::r#type::TypeData;
use crate::common::registry::Registry;
use crate::model::ark_signature::ClassSignature;

pub const BUILTIN_OBJECT: &str = "Object";
pub const BUILTIN_ARRAY: &str = "Array";
pub const BUILTIN_MAP: &str = "Map";
pub const BUILTIN_SET: &str = "Set";
pub const BUILTIN_REGEXP: &str = "RegExp";
pub const BUILTIN_BIGINT: &str = "BigInt";
pub const BUILTIN_FUNCTION: &str = "Function";

pub fn builtin_class_signature(class_name: &str) -> ClassSignature {
    ClassSignature::new(class_name, 0, None)
}

pub fn build_type_id_from_str(reg: &mut Registry, type_str: &str) -> u32 {
    match type_str {
        "boolean" => reg.type_canonicalizer.get_or_create_id(&TypeData::Boolean, false),
        "number" => reg.type_canonicalizer.get_or_create_id(&TypeData::Number, false),
        "string" => reg.type_canonicalizer.get_or_create_id(&TypeData::String, false),
        "undefined" => reg.type_canonicalizer.get_or_create_id(&TypeData::Undefined, false),
        "null" => reg.type_canonicalizer.get_or_create_id(&TypeData::Null, false),
        "any" => reg.type_canonicalizer.get_or_create_id(&TypeData::Any, false),
        "void" => reg.type_canonicalizer.get_or_create_id(&TypeData::Void, false),
        "never" => reg.type_canonicalizer.get_or_create_id(&TypeData::Never, false),
        "bigint" => reg.type_canonicalizer.get_or_create_id(&TypeData::BigInt, false),
        "RegularExpression" => {
            let sig = builtin_class_signature(BUILTIN_REGEXP);
            reg.class_type_id(&sig, None)
        }
        _ => reg.unclear_reference_type_id(type_str, None),
    }
}
