#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LanguageVariant(pub u32);

impl LanguageVariant {
    pub const STANDARD: LanguageVariant = LanguageVariant(0);
    pub const JSX: LanguageVariant = LanguageVariant(1);
}
