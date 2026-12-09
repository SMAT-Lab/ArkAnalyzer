const fs = require('fs');
const path = require('path');
require('../../../lib');
const { buildTypeFromPreStr, buildModifiers, buildDecorators, buildHeritageClauses, handleQualifiedName, handlePropertyAccessExpression } = require('../../../lib/core/model/builder/builderUtils');
const { resolveChild } = require('../../../lib/core/base/Type');
const ts = require('ohos-typescript');

const outDir = path.join(__dirname, '..', '..', 'research', 'builder-utils-golden');
fs.mkdirSync(outDir, { recursive: true });

const src = `@Entry
@Component
export default class Bar {
  @Link x: number;
  @Prop('x') title: string;
  @Link(() => y) z: number;
  @Watch('onChanged') w: string;
  protected readonly y: string = 'a';
  private static bar(): void {}
  public async baz(): Promise<void> {}
  static method(): void {}
}
class Gen<T extends object, in U, out V> { m<K>(a: K): void {} }
@obj.dec
class Skip {}
export declare function fn(): void;
abstract class Abs { abstract m(): void; }
`;
fs.writeFileSync(path.join(outDir, 'src.ts'), src);

const ops = [];
const golden = [];
function rec(op, result) {
    ops.push(op);
    golden.push(result);
}

const preStrs = [
    'BooleanKeyword', 'FalseKeyword', 'TrueKeyword',
    'NumberKeyword', 'NumericLiteral', 'FirstLiteralToken',
    'StringKeyword', 'StringLiteral',
    'UndefinedKeyword', 'NullKeyword', 'AnyKeyword', 'VoidKeyword', 'NeverKeyword', 'BigIntKeyword',
    'RegularExpression', 'ObjectKeyword', 'UnknownKeyword', 'ThisType',
    'Foo', 'MyClass', 'Array', 'Promise', 'number', 'string', 'SomeGenericType',
];
for (const preStr of preStrs) {
    rec({ op: 'preStr', preStr }, resolveChild(buildTypeFromPreStr(preStr)).toString());
}

const sf = ts.createSourceFile('src.ts', src, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
const nodes = [];
function walk(node) {
    if (ts.canHaveModifiers(node)) {
        const decorators = [...buildDecorators(node, sf)].map(d => ({ kind: d.getKind(), content: d.getContent(), param: d.getParam() }));
        nodes.push({ pos: node.pos, kind: node.kind, modifiers: buildModifiers(node), decorators });
    }
    ts.forEachChild(node, walk);
}
walk(sf);
rec({ op: 'nodes', path: path.join(outDir, 'src.ts') }, nodes);

const src2 = `namespace ns { export namespace sub { export type Type = number; } export class F {} export interface I {} }
class A extends ns.F implements ns.I {}
class B extends Base<string> {}
interface J extends ns.I {}
let x: ns.sub.Type;
const y = ns.obj.prop;
const z = 'str'.length;
const w = a.b.c;
`;
fs.writeFileSync(path.join(outDir, 'src2.ts'), src2);
const sf2 = ts.createSourceFile('src2.ts', src2, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
const qualifiedNames = [];
const propertyAccesses = [];
const heritage = [];
function walk2(node) {
    if (node.kind === ts.SyntaxKind.QualifiedName) {
        qualifiedNames.push(handleQualifiedName(node));
    }
    if (node.kind === ts.SyntaxKind.PropertyAccessExpression) {
        propertyAccesses.push(handlePropertyAccessExpression(node));
    }
    if (node.heritageClauses) {
        heritage.push({ pos: node.pos, kind: node.kind, clauses: [...buildHeritageClauses(node.heritageClauses, sf2)] });
    }
    ts.forEachChild(node, walk2);
}
walk2(sf2);
rec({ op: 'qualifiedNames', path: path.join(outDir, 'src2.ts') }, qualifiedNames);
rec({ op: 'propertyAccesses', path: path.join(outDir, 'src2.ts') }, propertyAccesses);
rec({ op: 'heritage', path: path.join(outDir, 'src2.ts') }, heritage);

fs.writeFileSync(path.join(outDir, 'ops.json'), JSON.stringify(ops));
fs.writeFileSync(path.join(outDir, 'golden.json'), JSON.stringify(golden));
console.log('ops', ops.length, 'nodes', nodes.length, 'qn', qualifiedNames.length, 'pa', propertyAccesses.length, 'heritage', heritage.length, '->', outDir);