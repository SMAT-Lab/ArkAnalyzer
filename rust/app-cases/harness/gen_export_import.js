const fs = require('fs');
const path = require('path');
require('../../../lib');
const { ExportInfo, ExportType } = require('../../../lib/core/model/ArkExport');
const { ImportInfo, ImportType } = require('../../../lib/core/model/ArkImport');
const { ModifierType } = require('../../../lib/core/model/ArkBaseModel');

const ops = [];
const results = [];
function rec(op, result) { ops.push(op); results.push(result); }

for (const t of [ExportType.NAME_SPACE, ExportType.CLASS, ExportType.METHOD, ExportType.LOCAL, ExportType.TYPE, ExportType.UNKNOWN]) {
    const e = new ExportInfo.Builder().exportClauseName('foo').exportClauseType(t).build();
    rec({ op: 'exportType', type: t }, e.getExportClauseType());
}
for (const [nba, ecn] of [[undefined, 'foo'], ['bar', 'foo'], ['default', 'foo']]) {
    const b = new ExportInfo.Builder().exportClauseName(ecn);
    if (nba !== undefined) b.nameBeforeAs(nba);
    const e = b.build();
    rec({ op: 'exportOriginName', nameBeforeAs: nba ?? null, clause: ecn }, e.getOriginName());
}
for (const [from, nba, mod] of [[undefined, undefined, 0], [undefined, undefined, ModifierType.DEFAULT], ['./x', 'default', 0], ['./x', 'other', 0], ['./x', undefined, ModifierType.DEFAULT]]) {
    const b = new ExportInfo.Builder().exportClauseName('foo').modifiers(mod);
    if (from !== undefined) b.exportFrom(from);
    if (nba !== undefined) b.nameBeforeAs(nba);
    const e = b.build();
    rec({ op: 'exportIsDefault', from: from ?? null, nameBeforeAs: nba ?? null, modifiers: mod }, e.isDefault());
}

for (const t of [ImportType.NONE_IMPORT, ImportType.IDENTIFIER_IMPORT, ImportType.NAMED_IMPORTS_IMPORT, ImportType.NAMESPACE_IMPORT, ImportType.EQUALS_IMPORT, ImportType.TYPE_ALIAS_IMPORT]) {
    const i = new ImportInfo();
    i.setImportTypeTag(t);
    rec({ op: 'importType', type: t }, { tag: i.getImportTypeTag(), str: i.getImportType() });
}
for (const [nba, icn] of [[undefined, 'foo'], ['bar', 'foo'], ['default', 'foo']]) {
    const i = new ImportInfo();
    i.setImportClauseName(icn);
    if (nba !== undefined) i.setNameBeforeAs(nba);
    rec({ op: 'importOriginName', nameBeforeAs: nba ?? null, clause: icn }, i.getOriginName());
}
for (const [nba, t] of [[undefined, ImportType.NONE_IMPORT], [undefined, ImportType.IDENTIFIER_IMPORT], ['default', ImportType.NAMED_IMPORTS_IMPORT], ['other', ImportType.IDENTIFIER_IMPORT]]) {
    const i = new ImportInfo();
    i.setImportTypeTag(t);
    if (nba !== undefined) i.setNameBeforeAs(nba);
    rec({ op: 'importIsDefault', nameBeforeAs: nba ?? null, type: t }, i.isDefault());
}

const outDir = path.join(__dirname, '..', '..', 'research', 'export-import-golden');
fs.mkdirSync(outDir, { recursive: true });
fs.writeFileSync(path.join(outDir, 'ops.json'), JSON.stringify(ops));
fs.writeFileSync(path.join(outDir, 'golden.json'), JSON.stringify(results));
console.log('ops', ops.length, '->', outDir);