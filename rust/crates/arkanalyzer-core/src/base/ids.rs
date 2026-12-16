//! Typed identifiers for scene-owned storage.
//!
//! The newtypes are deliberately thin (no `Deref` to the raw id) so that a
//! function taking a `TypeId` cannot be called with a statement id by mistake.

macro_rules! id_newtype {
    ($name:ident, $raw:ty) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
        pub struct $name($raw);

        impl $name {
            pub const fn new(raw: $raw) -> Self {
                Self(raw)
            }

            pub const fn get(self) -> $raw {
                self.0
            }
        }

        impl From<$raw> for $name {
            fn from(raw: $raw) -> Self {
                Self(raw)
            }
        }

        impl From<$name> for $raw {
            fn from(id: $name) -> Self {
                id.0
            }
        }
    };
}

id_newtype!(FileId, i32);
id_newtype!(ClassId, i32);
id_newtype!(FieldId, i32);
id_newtype!(NamespaceId, i32);
id_newtype!(MethodId, u32);
id_newtype!(StmtId, u32);
id_newtype!(ValueId, u32);
id_newtype!(BlockId, u32);

id_newtype!(TypeId, u32);

impl TypeId {
    pub const fn is_formal(self) -> bool {
        self.0 != 0 && (self.0 & crate::common::consts::TEMP_TYPE_MASK) == 0
    }

    pub const fn is_temp(self) -> bool {
        self.0 >= crate::common::consts::TEMP_TYPE_BASE
    }

    pub const fn is_unclear(self) -> bool {
        self.0 == 0 || (self.0 & crate::common::consts::TEMP_TYPE_MASK) != 0
    }
}
