#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ScriptKind(pub u32);

impl ScriptKind {
    pub const UNKNOWN: ScriptKind = ScriptKind(0);
    pub const JS: ScriptKind = ScriptKind(1);
    pub const JSX: ScriptKind = ScriptKind(2);
    pub const TS: ScriptKind = ScriptKind(3);
    pub const TSX: ScriptKind = ScriptKind(4);
    pub const EXTERNAL: ScriptKind = ScriptKind(5);
    pub const JSON: ScriptKind = ScriptKind(6);
    pub const DEFERRED: ScriptKind = ScriptKind(7);
    pub const ETS: ScriptKind = ScriptKind(8);
}
