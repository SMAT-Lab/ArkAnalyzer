use arkanalyzer::{MethodSignature, Scene};
use napi_derive::napi;

use crate::convert::r#type::{TypeDto, type_dto};

#[napi(object)]
pub struct ParameterDto {
    pub name: String,
    pub r#type: TypeDto,
    pub optional: bool,
    pub rest: bool,
}

#[napi(object)]
pub struct SignatureDto {
    pub text: String,
    pub name: String,
    pub declaring_class: String,
    pub declaring_file: String,
    pub parameters: Vec<ParameterDto>,
    pub return_type: TypeDto,
    pub static_flag: bool,
}

pub fn file_name_of(scene: &Scene, file_sig_id: i32) -> String {
    if file_sig_id < 0 {
        return String::new();
    }
    scene
        .registry
        .file_sig_canonicalizer
        .get(file_sig_id as usize)
        .map(|signature| signature.file_name.clone())
        .unwrap_or_default()
}

pub fn method_signature_dto(scene: &Scene, signature: &MethodSignature) -> SignatureDto {
    let sub = &signature.method_sub_signature;
    let parameters = sub
        .parameters
        .iter()
        .map(|parameter| ParameterDto {
            name: parameter.name.clone(),
            r#type: type_dto(scene, parameter.type_id),
            optional: parameter.optional,
            rest: parameter.rest_flag,
        })
        .collect();
    let class_signature = if signature.declaring_class_sig_id >= 0 {
        scene.registry.class_sig_canonicalizer.get(signature.declaring_class_sig_id as usize)
    } else {
        None
    };
    let declaring_class = class_signature.as_ref().map(|class| class.class_name.clone()).unwrap_or_default();
    let declaring_file = class_signature.as_ref().map(|class| file_name_of(scene, class.declaring_file_sig_id)).unwrap_or_default();
    SignatureDto {
        text: signature.to_string_repr(&scene.registry),
        name: sub.method_name.clone(),
        declaring_class,
        declaring_file,
        parameters,
        return_type: type_dto(scene, sub.return_type_id),
        static_flag: sub.static_flag,
    }
}
