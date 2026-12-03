const fs = require('fs');
const path = require('path');
const ts = require('ohos-typescript');

const corpusPath = process.argv[2];
const outDir = process.argv[3];

function blankJsDocOpeners(sourceText) {
    const scanner = ts.createScanner(ts.ScriptTarget.Latest, false, ts.LanguageVariant.Standard, sourceText);
    const openers = [];
    for (let token = scanner.scan(); token !== ts.SyntaxKind.EndOfFileToken; token = scanner.scan()) {
        if (token === ts.SyntaxKind.MultiLineCommentTrivia) {
            const pos = scanner.getTokenPos();
            if (sourceText.startsWith('/**', pos) && sourceText[pos + 3] !== '/') {
                openers.push(pos);
            }
        }
    }
    if (openers.length === 0) return sourceText;
    const parts = [];
    let last = 0;
    for (const pos of openers) {
        parts.push(sourceText.slice(last, pos + 2), ' ');
        last = pos + 3;
    }
    parts.push(sourceText.slice(last));
    return parts.join('');
}

function main() {
    fs.mkdirSync(outDir, { recursive: true });
    const corpus = fs.readFileSync(corpusPath, 'utf8').trim().split('\n').filter(Boolean);
    const manifest = [];
    corpus.forEach((file, i) => {
        let text = fs.readFileSync(file, 'utf8');
        const isDecl = /\.d\.(ts|ets)$/.test(file);
        if (isDecl) text = blankJsDocOpeners(text);
        const isEts = file.endsWith('.ets') || file.endsWith('.d.ets');
        const scanner = ts.createScanner(ts.ScriptTarget.Latest, true, ts.LanguageVariant.Standard, text);
        scanner.setEtsContext(isEts);
        const tokens = [];
        for (;;) {
            const k = scanner.scan();
            tokens.push({
                k,
                tp: scanner.getTokenPos(),
                ep: scanner.getTextPos(),
                v: scanner.getTokenValue(),
                f: scanner.getTokenFlags(),
            });
            if (k === ts.SyntaxKind.EndOfFileToken) break;
        }
        const name = `${String(i).padStart(3, '0')}-${path.basename(file)}.tokens.json`;
        fs.writeFileSync(path.join(outDir, name), JSON.stringify({ fileName: file, textLength: text.length, tokens }));
        manifest.push({ index: i, file, name, tokens: tokens.length });
    });
    fs.writeFileSync(path.join(outDir, 'manifest.json'), JSON.stringify(manifest, null, 2));
    process.stdout.write(`${JSON.stringify({ files: manifest.length, totalTokens: manifest.reduce((a, m) => a + m.tokens, 0) })}\n`);
}

main();
