const fs = require('fs');
const ts = require('ohos-typescript');
const { parseArkSourceFile } = require('../../../lib/utils/parseArkSourceFile');
const { ETS_COMPILER_OPTIONS } = require('../../../lib/core/common/EtsConst');

function visit(node, sf) {
    const o = { kind: node.kind, pos: node.pos, end: node.end, flags: node.flags };
    const kids = [];
    ts.forEachChild(node, (c) => {
        kids.push(visit(c, sf));
    });
    if (kids.length) {
        o.children = kids;
    } else {
        o.text = node.getText(sf);
    }
    return o;
}

const file = process.argv[2];
const out = process.argv[3];
const text = fs.readFileSync(file, 'utf8');
const sf = parseArkSourceFile(file, text, false, ETS_COMPILER_OPTIONS);
const ast = visit(sf, sf);
fs.writeFileSync(out, JSON.stringify({ fileName: file, textLength: sf.text.length, statementCount: sf.statements.length, parseDiagnostics: sf.parseDiagnostics.length, ast }));
process.stdout.write(`${JSON.stringify({ statementCount: sf.statements.length, parseDiagnostics: sf.parseDiagnostics.length })}\n`);
