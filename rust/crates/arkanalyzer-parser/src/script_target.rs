#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ScriptTarget(pub u32);

impl ScriptTarget {
    pub const ES3: ScriptTarget = ScriptTarget(0);
    pub const ES5: ScriptTarget = ScriptTarget(1);
    pub const ES2015: ScriptTarget = ScriptTarget(2);
    pub const ES2016: ScriptTarget = ScriptTarget(3);
    pub const ES2017: ScriptTarget = ScriptTarget(4);
    pub const ES2018: ScriptTarget = ScriptTarget(5);
    pub const ES2019: ScriptTarget = ScriptTarget(6);
    pub const ES2020: ScriptTarget = ScriptTarget(7);
    pub const ES2021: ScriptTarget = ScriptTarget(8);
    pub const ES2022: ScriptTarget = ScriptTarget(9);
    pub const ES_NEXT: ScriptTarget = ScriptTarget(99);
    pub const JSON: ScriptTarget = ScriptTarget(100);
    pub const LATEST: ScriptTarget = ScriptTarget(99);
}
