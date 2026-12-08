const fs = require('fs');
const path = require('path');
const ts = require('ohos-typescript');

const src = `@Component
export struct Foo {
  @State count: number = 0;
  @Prop title: string;
  private static bar(): void {}
  public async baz(): Promise<void> {}
}
@Entry
@Component
export default class Bar {
  @Link x: number;
  protected readonly y: string = 'a';
  static method(): void {}
}
export declare function fn(): void;
abstract class Abs { abstract m(): void; }
interface I { @dec prop: number; }
`;

const sf = ts.createSourceFile('test.ts', src, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
const records = [];
function walk(node) {
    if (ts.canHaveModifiers(node)) {
        const mods = ts.getModifiers(node);
        const decs = ts.getAllDecorators(node);
        if ((mods && mods.length) || (decs && decs.length)) {
            records.push({
                pos: node.pos,
                kind: node.kind,
                modifiers: mods ? mods.map(m => m.kind) : [],
                decorators: decs ? decs.map(d => d.expression ? d.expression.getText(sf) : '') : [],
                text: node.getText(sf),
            });
        }
    }
    ts.forEachChild(node, walk);
}
walk(sf);

const outDir = path.join(__dirname, '..', '..', 'research', 'utilities-golden');
fs.mkdirSync(outDir, { recursive: true });
fs.writeFileSync(path.join(outDir, 'src.ts'), src);
fs.writeFileSync(path.join(outDir, 'golden.json'), JSON.stringify(records));
console.log('records', records.length, '->', outDir);