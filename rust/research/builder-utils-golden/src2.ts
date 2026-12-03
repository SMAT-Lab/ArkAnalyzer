namespace ns { export namespace sub { export type Type = number; } export class F {} export interface I {} }
class A extends ns.F implements ns.I {}
class B extends Base<string> {}
interface J extends ns.I {}
let x: ns.sub.Type;
const y = ns.obj.prop;
const z = 'str'.length;
const w = a.b.c;
