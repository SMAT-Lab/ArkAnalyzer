import { configure, getLogger } from 'log4js';
import * as fs from 'fs';
const logger = getLogger();
let count = 0;
var total = 1 + 2 * 3 - 4 / 2;
const flag = true && false || !count;
const arr = [1, 2, 3, 4, 5];
const obj = { a: 1, b: 'hi', c: [1, 2], d: { x: 1 } };
const s = `hello ${count} world ${total + 1}`;
const re = /\d{2,}/g;
function add(a: number, b: number): number {
    return a + b;
}
function loop(n: number) {
    let acc = 0;
    for (let i = 0; i < n; i++) {
        if (i % 2 === 0) {
            acc += i;
        } else {
            continue;
        }
    }
    while (acc > 0) {
        acc--;
    }
    return acc;
}
const x = obj.a;
const y = arr[0];
const z = add(1, 2);
const w = new Error('boom');
const t = count > 0 ? 'pos' : 'neg';
const u = (count + 1) * 2;
logger.info(s);
export { add as plus };
export const value = 42;
export default 123;
