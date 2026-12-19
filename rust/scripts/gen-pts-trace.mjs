#!/usr/bin/env node
/*
 * Copyright (c) 2026 Huawei Device Co., Ltd.
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

// Generates the points-to data-structure trace that
// `arkanalyzer-core/tests/pta_data_structures.rs` replays against the Rust port.
//
// The trace is recorded from the TypeScript implementation, so the Rust side is
// compared with the original instead of with hand-written expectations.
//
// Usage (from the repository root, after `npm run build`):
//   node rust/scripts/gen-pts-trace.mjs
import { createRequire } from 'node:module';
import { writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const { SparseBitVector } = require(path.join(repoRoot, 'lib/utils/SparseBitVector.js'));
const { PtsSet, PtsBV, DiffPTData } = require(path.join(repoRoot, 'lib/callgraph/pointerAnalysis/PtsDS.js'));
const { CallSiteContext, ObjContext, FuncContext, Context, ContextCache } = require(path.join(repoRoot, 'lib/callgraph/pointerAnalysis/context/Context.js'));
const { ContextItemManager } = require(path.join(repoRoot, 'lib/callgraph/pointerAnalysis/context/ContextItem.js'));
const { KCallSiteContextSelector, KObjContextSelector, KFuncContextSelector, emptyID } = require(
    path.join(repoRoot, 'lib/callgraph/pointerAnalysis/context/ContextSelector.js')
);
const { IsCollectionClass, getBuiltInApiType, BuiltApiType, getContainerFieldSignature } = require(
    path.join(repoRoot, 'lib/callgraph/pointerAnalysis/PTAUtils.js')
);
const { PointerAnalysisConfig, PtaAnalysisScale, ContextType } = require(path.join(repoRoot, 'lib/callgraph/pointerAnalysis/PointerAnalysisConfig.js'));

function vectorOf(bits, elementSize) {
    const vector = new SparseBitVector(elementSize);
    for (const bit of bits) {
        vector.set(bit);
    }
    return vector;
}

const sparseOps = [
    ['set', 3],
    ['set', 70],
    ['set', 3],
    ['test', 70],
    ['test', 5],
    ['union', [1, 2, 70, 129]],
    ['intersect', [3, 70, 129]],
    ['subtract', [129]],
    ['reset', 70],
    ['testAndSet', 5],
    ['testAndSet', 5],
    ['union', [5, 200]],
    ['intersect', [5]],
    ['clear'],
];

const sparseOpsSmall = [
    ['set', 0],
    ['set', 15],
    ['set', 16],
    ['set', 31],
    ['union', [8, 40]],
    ['intersect', [16, 31]],
    ['subtract', [16]],
];

function runSparse(elementSize, ops) {
    const vector = new SparseBitVector(elementSize);
    const snapshots = [];
    for (const [op, arg] of ops) {
        let result = null;
        switch (op) {
            case 'set':
                vector.set(arg);
                break;
            case 'reset':
                vector.reset(arg);
                break;
            case 'clear':
                vector.clear();
                break;
            case 'test':
                result = vector.test(arg);
                break;
            case 'testAndSet':
                result = vector.testAndSet(arg);
                break;
            case 'union':
                result = vector.unionWith(vectorOf(arg, elementSize));
                break;
            case 'intersect':
                result = vector.intersectWith(vectorOf(arg, elementSize));
                break;
            case 'subtract':
                result = vector.subtractWith(vectorOf(arg, elementSize));
                break;
            default:
                throw new Error(`unknown sparse op ${op}`);
        }
        const first = vector.findFirst();
        snapshots.push({ result, bits: [...vector], count: vector.count(), first: first < 0 ? null : first, empty: vector.isEmpty() });
    }
    return { elementSize, ops, snapshots };
}

const ptsOps = [
    ['insert', 5],
    ['insert', 5],
    ['contains', 5],
    ['union', [7, 9]],
    ['remove', 5],
    ['contains', 5],
    ['subtract', [9, 11]],
    ['contains', 7],
    ['clear'],
];

function runPts(kind) {
    const Ctor = kind === 'PtsSet' ? PtsSet : PtsBV;
    const collection = new Ctor();
    const snapshots = [];
    for (const [op, arg] of ptsOps) {
        let result = null;
        switch (op) {
            case 'insert':
                result = collection.insert(arg);
                break;
            case 'remove':
                result = collection.remove(arg);
                break;
            case 'contains':
                result = collection.contains(arg);
                break;
            case 'clear':
                collection.clear();
                break;
            case 'union': {
                const other = new Ctor();
                for (const elem of arg) {
                    other.insert(elem);
                }
                result = collection.union(other);
                break;
            }
            case 'subtract': {
                const other = new Ctor();
                for (const elem of arg) {
                    other.insert(elem);
                }
                result = collection.subtract(other);
                break;
            }
            default:
                throw new Error(`unknown pts op ${op}`);
        }
        snapshots.push({ result, items: [...collection], count: collection.count(), empty: collection.isEmpty() });
    }
    return { kind, ops: ptsOps, snapshots };
}

const diffOps = [
    ['add', 0, 5],
    ['add', 0, 7],
    ['add', 0, 5],
    ['add', 1, 5],
    ['unionDiff', 1, 0],
    ['unionPts', 2, 1],
    ['flush', 0],
    ['add', 0, 9],
    ['resetElem', 2],
    ['removeElem', 1, 5],
    ['calculateDiff', 2, 0],
    ['clearDiff', 0],
    ['clearPropa', 0],
    ['flush', 9],
];

function mapEntries(map) {
    const entries = [];
    for (const [key, value] of map) {
        entries.push([key, [...value]]);
    }
    return entries;
}

function runDiff(Ctor) {
    const data = new DiffPTData(Ctor);
    const snapshots = [];
    for (const [op, first, second] of diffOps) {
        let result = null;
        switch (op) {
            case 'add':
                result = data.addPts(first, second);
                break;
            case 'resetElem':
                result = data.resetElem(first);
                break;
            case 'unionDiff':
                result = data.unionDiffPts(first, second);
                break;
            case 'unionPts':
                result = data.unionPts(first, second);
                break;
            case 'removeElem':
                result = data.removePtsElem(first, second);
                break;
            case 'flush':
                data.flush(first);
                break;
            case 'clearDiff':
                data.clearDiffPts(first);
                break;
            case 'clearPropa':
                data.clearPropaPts(first);
                break;
            case 'calculateDiff':
                result = [...data.calculateDiff(first, second)];
                break;
            default:
                throw new Error(`unknown diff op ${op}`);
        }
        snapshots.push({ result, diff: mapEntries(data.diffPtsMap), propa: mapEntries(data.getAllPropaPts()) });
    }
    return { kind: Ctor.name, ops: diffOps, snapshots };
}


function runContext() {
    const manager = new ContextItemManager();
    const itemOps = [
        ['cs', 100, 7],
        ['cs', 100, 7],
        ['cs', 101, 8],
        ['obj', 42],
        ['obj', 42],
        ['func', 7],
        ['func', 8],
        ['cs', 102, 7],
    ];
    const items = [];
    for (const [kind, first, second] of itemOps) {
        let id;
        if (kind === 'cs') {
            id = manager.getOrCreateCallSiteItem(first, second).id;
        } else if (kind === 'obj') {
            id = manager.getOrCreateObjectItem(first).id;
        } else {
            id = manager.getOrCreateFuncItem(first).id;
        }
        items.push({ kind, args: kind === 'cs' ? [first, second] : [first], id, signature: manager.getItem(id).getSignature() });
    }

    const contexts = [];
    const record = ctx => {
        contexts.push({
            str: ctx.toString(),
            length: ctx.length(),
            elems: Array.from({ length: ctx.length() }, (_, index) => ctx.get(index)),
            kind: ctx.constructor.name,
        });
    };
    let ctx = CallSiteContext.newEmpty();
    record(ctx);
    ctx = Context.newKLimitedContext(ctx, 10, 2);
    record(ctx);
    ctx = Context.newKLimitedContext(ctx, 11, 2);
    record(ctx);
    ctx = Context.newKLimitedContext(ctx, 12, 2);
    record(ctx);
    ctx = Context.kLimitedContext(ctx, 1);
    record(ctx);
    record(Context.newKLimitedContext(CallSiteContext.new([1, 2, 3]), 9, 0));
    record(ObjContext.new([4]).append(0, 42, 2, manager));
    record(FuncContext.new([]).append(0, 7, 3, manager));

    const cache = new ContextCache();
    const cacheOps = [];
    const firstContext = CallSiteContext.new([1, 2]);
    cacheOps.push({ op: 'new', id: cache.getOrNewContextID(firstContext) });
    cacheOps.push({ op: 'same', id: cache.getOrNewContextID(CallSiteContext.new([1, 2])) });
    cacheOps.push({ op: 'lookup', id: cache.getContextID(firstContext) ?? null });
    cacheOps.push({ op: 'update', ok: cache.updateContext(0, CallSiteContext.new([3]), firstContext) });
    cacheOps.push({ op: 'after', id: cache.getContextID(CallSiteContext.new([3])) ?? null });
    cacheOps.push({ op: 'old', id: cache.getContextID(firstContext) ?? null });
    cacheOps.push({ op: 'get', str: cache.getContext(0)?.toString() ?? null });
    cacheOps.push({ op: 'get-missing', str: cache.getContext(99)?.toString() ?? null });
    cacheOps.push({ op: 'update-missing', ok: cache.updateContext(9, CallSiteContext.new([9]), CallSiteContext.new([8])) });

    const scripts = {
        callsite: [
            ['empty', 7],
            ['select', 0, 100, 7],
            ['select', 0, 101, 8],
            ['select', 1, 102, 7],
            ['select', 999, 103, 7],
            ['select', 0, 104, null],
        ],
        obj: [
            ['empty', 0],
            ['select', 0, 0, 0, -1],
            ['select', 0, 0, 0, 42],
            ['select', 1, 0, 0, 43],
            ['select', 999, 0, 0, 44],
        ],
        func: [
            ['empty', 7],
            ['select', 0, 0, 8],
            ['select', 1, 0, 9],
            ['select', 999, 0, 10],
        ],
    };

    function runSelector(kind, k, script) {
        const selector =
            kind === 'callsite' ? new KCallSiteContextSelector(k) : kind === 'obj' ? new KObjContextSelector(k) : new KFuncContextSelector(k);
        const snapshots = [];
        for (const step of script) {
            let out;
            if (step[0] === 'empty') {
                out = selector.emptyContext(step[1]);
            } else {
                const [, caller, callSiteId, callee, obj] = step;
                const callSite = { id: callSiteId, getCalleeFuncID: () => (callee === null ? undefined : callee) };
                out = selector.selectContext(caller, callSite, obj ?? emptyID, callee ?? 0);
            }
            const context = selector.ctxCache.getContext(out);
            snapshots.push({ step: step.join(','), id: out === undefined ? null : out, ctx: context ? context.toString() : null });
        }
        return { kind, k, script, snapshots };
    }

    return {
        items,
        contexts,
        cacheOps,
        selectors: [runSelector('callsite', 2, scripts.callsite), runSelector('obj', 2, scripts.obj), runSelector('func', 2, scripts.func)],
    };
}


function runPtaUtils() {
    const classTexts = [
        '@built-in/lib.es2015.collection.d.ts: Set',
        '@built-in/lib.es2015.collection.d.ts: Map',
        '@built-in/lib.es5.d.ts: Array',
        '@proj/main.ts: Set',
        'Set',
    ];
    const methodTexts = [
        '@built-in/lib.es2015.collection.d.ts: SetConstructor.construct-signature()',
        '@built-in/lib.es2015.collection.d.ts: MapConstructor.construct-signature()',
        '@built-in/lib.es5.d.ts: ArrayConstructor.construct-signature()',
        '@built-in/lib.es2015.collection.d.ts: Set.add(T)',
        '@built-in/lib.es2015.collection.d.ts: Set.forEach(cb)',
        '@built-in/lib.es2015.collection.d.ts: Map.set(K, V)',
        '@built-in/lib.es2015.collection.d.ts: Map.get(K)',
        '@built-in/lib.es2015.collection.d.ts: Map.forEach(cb)',
        '@built-in/lib.es5.d.ts: Array.push(T[])',
        '@built-in/lib.es5.d.ts: Array.forEach(cb)',
        '@built-in/lib.es5.d.ts: Function.call(thisArg)',
        '@built-in/lib.es5.d.ts: Function.apply(thisArg)',
        '@built-in/lib.es5.d.ts: Function.bind(thisArg)',
        'lib.es5.d.ts: Function.callback(x)',
        '@proj/main.ts: Foo.bar()',
    ];
    const containers = ['Set', 'Map', 'Array'].map(name => {
        const signature = getContainerFieldSignature(name);
        return { name, fieldName: signature.getFieldName(), stable: getContainerFieldSignature(name) === signature };
    });
    return {
        classes: classTexts.map(text => ({ text, collection: IsCollectionClass({ toString: () => text }) })),
        methods: methodTexts.map(text => {
            const apiType = getBuiltInApiType({ toString: () => text });
            return { text, type: BuiltApiType[apiType] };
        }),
        containers,
    };
}

function runPtaConfig() {
    const fs = require('node:fs');
    const os = require('node:os');
    const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'pta-config-'));
    const config = PointerAnalysisConfig.create(
        2,
        directory,
        true,
        true,
        false,
        PtaAnalysisScale.WholeProgram,
        0,
        ContextType.CallSite
    );
    const snapshot = {
        kLimit: config.kLimit,
        contextType: config.contextType,
        outputDirectoryExists: fs.existsSync(directory),
        detectTypeDiff: config.detectTypeDiff,
        dotDump: config.dotDump,
        debug: config.debug,
        analysisScale: config.analysisScale,
        ptsCollectionType: config.ptsCollectionType,
        ctorName: config.ptsCollectionCtor.name,
    };
    let error = null;
    try {
        PointerAnalysisConfig.create(6, directory);
    } catch (caught) {
        error = caught.message;
    }
    fs.rmSync(directory, { recursive: true, force: true });
    return { snapshot, error };
}

const trace = {
    schema: 'arkanalyzer/pts-trace@1',
    source: 'lib/utils/SparseBitVector.js + lib/callgraph/pointerAnalysis/PtsDS.js',
    sparse: [runSparse(64, sparseOps), runSparse(32, sparseOpsSmall)],
    pts: [runPts('PtsSet'), runPts('PtsBV')],
    diff: [runDiff(PtsSet), runDiff(PtsBV)],
    context: runContext(),
    ptaUtils: runPtaUtils(),
    ptaConfig: runPtaConfig(),
};

const target = path.join(repoRoot, 'rust/crates/arkanalyzer-core/tests/fixtures/pta/pts_trace.json');
writeFileSync(target, `${JSON.stringify(trace, null, 2)}\n`);
console.log(`wrote ${target}`);
