use crate::base::position::FullPosition;
use indexmap::IndexMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArkMetadataKind {
    LeadingComments,
    TrailingComments,
    JsDoc,
    EnumInitTypeUser,
}

#[derive(Clone, Debug)]
pub struct CommentItem {
    pub content: String,
    pub position: FullPosition,
}

#[derive(Clone, Debug)]
pub struct JsDocParamItem {
    pub name: String,
    pub type_: Option<String>,
    pub description: String,
}

#[derive(Clone, Debug)]
pub struct JsDocTagItem {
    pub name: String,
    pub description: String,
}

#[derive(Clone, Debug)]
pub struct JsDocReturnItem {
    pub type_: Option<String>,
    pub description: String,
}

#[derive(Clone, Debug)]
pub struct JsDocThrowItem {
    pub type_: Option<String>,
    pub description: String,
}

#[derive(Clone, Debug, Default)]
pub struct JsDocBlock {
    pub description: String,
    pub params: Vec<JsDocParamItem>,
    pub tags: Vec<JsDocTagItem>,
    pub returns: Vec<JsDocReturnItem>,
    pub throws: Vec<JsDocThrowItem>,
}

#[derive(Clone, Debug)]
pub enum ArkMetadataType {
    Comments(Vec<CommentItem>),
    JsDoc(Vec<JsDocBlock>),
    EnumInitTypeUser(bool),
}

#[derive(Clone, Debug, Default)]
pub struct ArkMetadata {
    metadata: IndexMap<ArkMetadataKind, ArkMetadataType>,
}

impl ArkMetadata {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn get(&self, kind: ArkMetadataKind) -> Option<&ArkMetadataType> {
        self.metadata.get(&kind)
    }
    pub fn set(&mut self, kind: ArkMetadataKind, value: ArkMetadataType) {
        self.metadata.insert(kind, value);
    }
}
