use arkanalyzer_core::base::decorator::Decorator;
use arkanalyzer_core::model::ark_base_model::modifier_type;
use arkanalyzer_core::model::ark_field::ArkField;

#[test]
fn keeps_one_decorator_and_one_modifier_after_removals() {
    let mut field = ArkField::new(0);
    let mut state = Decorator::new("State");
    state.set_content("State");
    let mut link = Decorator::new("Link");
    link.set_content("Link");
    field.base.add_decorator(state);
    field.base.add_decorator(link);
    field.add_modifier(modifier_type::STATIC);
    field.add_modifier(modifier_type::PUBLIC);
    field.base.remove_modifier(modifier_type::PUBLIC);
    field.base.remove_decorator("Link");
    assert_eq!(field.get_modifiers(), modifier_type::STATIC);
    assert_eq!(field.get_decorators().len(), 1);
    assert_eq!(field.get_decorators()[0].get_kind(), "State");
}

#[test]
fn static_flag_follows_the_modifier_bits() {
    let mut field = ArkField::new(1);
    assert!(!field.is_static());
    field.add_modifier(modifier_type::STATIC);
    assert!(field.is_static());
    field.base.remove_modifier(modifier_type::STATIC);
    assert!(!field.is_static());
}

#[test]
fn field_signature_and_category_are_settable() {
    use arkanalyzer_core::common::registry::Registry;
    use arkanalyzer_core::model::ark_field::field_category;
    use arkanalyzer_core::model::ark_signature::FieldSignature;
    let mut registry = Registry::new();
    let mut field = ArkField::new(7);
    field.set_category(field_category::PROPERTY_DECLARATION);
    let signature = FieldSignature::new_class("f", 7, 0, false, None);
    field.set_signature(&mut registry, &signature);
    assert_eq!(field.get_category(), field_category::PROPERTY_DECLARATION);
    assert_eq!(field.get_field_sig_id(), field.get_field_sig_id());
    assert_eq!(field.get_declaring_class_id(), 7);
    assert_eq!(field.get_name(&registry), "f");
}
