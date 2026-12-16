/*
 * Copyright (c) 2024-2025 Huawei Device Co., Ltd.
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

import {
    ArkMethod, BasicBlock, DEFAULT_ARK_CLASS_NAME, DEFAULT_ARK_METHOD_NAME, FullPosition, ModelUtils, Scene, SceneConfig,
    SignatureCanonicalizerRegistry, Stmt,
} from '../../src';
import { assert, expect } from 'vitest';
import { ArkIRMethodPrinter } from '../../src/save/arkir/ArkIRMethodPrinter';
import { ReachingDefProblem } from '../../src/core/dataflow/ReachingDef';
import { MFPDataFlowSolver } from '../../src/core/dataflow/GenericDataFlow';

interface ReachingDefNodeMap {
    [nodeId: string]: string;
}

interface ReachingDefExpectSolution {
    in: ReachingDefNodeMap;
    out: ReachingDefNodeMap;
}

export function buildScene(projectPath: string, needInferTypes: boolean = true) {
    SignatureCanonicalizerRegistry.dispose();
    const config: SceneConfig = new SceneConfig();
    config.buildFromProjectDir(projectPath);
    const scene = new Scene();
    scene.buildSceneFromProjectDir(config);
    if (needInferTypes) {
        scene.inferTypes();
    }
    return scene;
}

export function testFileStmts(scene: Scene, filePath: string, expectFileStmts: any): void {
    const arkFile = scene.getFiles().find(file => file.getName().endsWith(filePath));
    if (!arkFile) {
        assert.isDefined(arkFile);
        return;
    }
    const methods = ModelUtils.getAllMethodsInFile(arkFile);
    for (const expectMethod of expectFileStmts.methods) {
        const expectMethodName = expectMethod.name;
        const method = methods.find(method => method.getName() === expectMethodName);
        if (!method) {
            assert.isDefined(method);
            continue;
        }
        const stmts = method.getCfg()?.getStmts();
        if (!stmts) {
            assert.isDefined(stmts);
            continue;
        }
        assertStmtsEqual(stmts, expectMethod.stmts);
    }
}

export function testMethodStmts(
    scene: Scene,
    fileName: string,
    expectStmts: any[],
    className: string = DEFAULT_ARK_CLASS_NAME,
    methodName: string = DEFAULT_ARK_METHOD_NAME,
    assertPos: boolean = true
): void {
    const arkFile = scene.getFiles().find(file => file.getName().endsWith(fileName));
    const arkMethod = arkFile
        ?.getClassWithName(className)
        ?.getMethods(true)
        .find(method => method.getName() === methodName);
    const stmts = arkMethod?.getCfg()?.getStmts();
    if (!stmts) {
        assert.isDefined(stmts);
        return;
    }
    assertStmtsEqual(stmts, expectStmts, assertPos);
}

export function testMethodIR(
    scene: Scene,
    fileName: string,
    className: string = DEFAULT_ARK_CLASS_NAME,
    methodName: string = DEFAULT_ARK_METHOD_NAME,
    expectMethodIR: string
): void {
    const arkFile = scene.getFiles().find(file => file.getName().endsWith(fileName));
    const arkMethod = arkFile
        ?.getClassWithName(className)
        ?.getMethods()
        .find(method => method.getName() === methodName);
    assert.isDefined(arkMethod);
    const printer = new ArkIRMethodPrinter(arkMethod!);
    expect(printer.dump()).toEqual(expectMethodIR);
}

export function testBlocks(scene: Scene, filePath: string, methodName: string, expectBlocks: any[]): void {
    const arkFile = scene.getFiles().find(file => file.getName().endsWith(filePath));
    const arkMethod = arkFile
        ?.getDefaultClass()
        .getMethods()
        .find(method => method.getName() === methodName);
    const blocks = arkMethod?.getCfg()?.getBlocks();
    if (!blocks) {
        assert.isDefined(blocks);
        return;
    }
    const cfg = arkMethod?.getCfg();
    const stmtsLength = cfg?.getStmts().length;
    let linkedStmtCount = 0;
    for (const block of blocks) {
        for (const stmt of block.getStmts()) {
            assert(stmt.block === block);
            assert(stmt.getCfg() === cfg);
            linkedStmtCount++;
        }
    }
    assert(stmtsLength === linkedStmtCount);
    assertBlocksEqual(blocks, expectBlocks);
}

/** Like testBlocks, but selects the method by MethodSubSignature.toString() (e.g. PrintInfo(int)). */
export function testBlocksWithSignature(scene: Scene, filePath: string, className: string, methodSubSignature: string, expectBlocks: any[]): void {
    const arkFile = scene.getFiles().find(file => file.getName().endsWith(filePath));
    const arkClass = className ? (arkFile?.getClassWithName(className) ?? undefined) : arkFile?.getDefaultClass();
    const arkMethod = arkClass?.getMethods().find(method => method.getSubSignature().toString() === methodSubSignature);
    const blocks = arkMethod?.getCfg()?.getBlocks();
    if (!blocks) {
        assert.isDefined(blocks);
        return;
    }
    const cfg = arkMethod?.getCfg();
    const stmtsLength = cfg?.getStmts().length;
    let linkedStmtCount = 0;
    for (const block of blocks) {
        for (const stmt of block.getStmts()) {
            assert(stmt.block === block);
            assert(stmt.getCfg() === cfg);
            linkedStmtCount++;
        }
    }
    assert(stmtsLength === linkedStmtCount);
    assertBlocksEqual(blocks, expectBlocks);
}

export function testReachingDef(scene: Scene, filePath: string, methodName: string, expectSolution: ReachingDefExpectSolution): void {
    const arkFile = scene.getFiles().find(file => file.getName().endsWith(filePath));
    const arkMethod = arkFile
        ?.getDefaultClass()
        .getMethods()
        .find(method => method.getName() === methodName);
    assert(arkFile);
    assert(arkMethod);
    assert(expectSolution && expectSolution.in && expectSolution.out);

    let reachingDefProblem = new ReachingDefProblem(arkMethod);
    let mfpSolver = new MFPDataFlowSolver();
    let reachingDefSolution = mfpSolver.calculateMopSolutionForwards(reachingDefProblem);
    assert(Object.keys(expectSolution.in).length === reachingDefSolution.in.size);
    assert(Object.keys(expectSolution.out).length === reachingDefSolution.out.size);
    reachingDefSolution.in.forEach((defs, nodeId) => {
        const actual = defs ? Array.from(defs).join(', ') : '';
        assert(expectSolution.in && Object.prototype.hasOwnProperty.call(expectSolution.in, nodeId));
        const expected = expectSolution.in[nodeId];
        assert(actual === expected);
    });

    reachingDefSolution.out.forEach((defs, nodeId) => {
        const actual = defs ? Array.from(defs).join(', ') : '';
        assert(expectSolution.out && Object.prototype.hasOwnProperty.call(expectSolution.out, nodeId));
        const expected = expectSolution.out[nodeId];
        assert(actual === expected);
    });
}

export function assertBlocksEqual(blocks: Set<BasicBlock>, expectBlocks: any[]): void {
    expect(blocks.size).toEqual(expectBlocks.length);

    const blockMap = new Map<number, BasicBlock>();
    for (const block of blocks) {
        blockMap.set(block.getId(), block);
    }
    for (let i = 0; i < expectBlocks.length; i++) {
        const blockId = expectBlocks[i].id;
        const block = blockMap.get(blockId);
        if (!block) {
            assert.isDefined(block);
            return;
        }

        const stmts: string[] = [];
        for (const stmt of block.getStmts()) {
            stmts.push(stmt.toString());
        }
        expect(stmts).toEqual(expectBlocks[i].stmts);

        const preds: number[] = [];
        block.getPredecessors().forEach(predBlock => {
            preds.push(predBlock.getId());
        });
        expect(preds).toEqual(expectBlocks[i].preds);

        const succes: number[] = [];
        block.getSuccessors().forEach(succBlock => {
            succes.push(succBlock.getId());
        });
        expect(succes).toEqual(expectBlocks[i].succes);

        const exceptionalPreds: number[] = [];
        (block.getExceptionalPredecessorBlocks() ?? []).forEach(exceptionalPredBlock => {
            exceptionalPreds.push(exceptionalPredBlock.getId());
        });
        expect(exceptionalPreds).toEqual(expectBlocks[i].exceptionalPreds ?? []);

        const exceptionalSucces: number[] = [];
        (block.getExceptionalSuccessorBlocks() ?? []).forEach(exceptionalSucceBlock => {
            exceptionalSucces.push(exceptionalSucceBlock.getId());
        });
        expect(exceptionalSucces).toEqual(expectBlocks[i].exceptionalSucces ?? []);
    }
}

export function assertClassBlocksEqual(method: ArkMethod | undefined, expectBlocks: any[]): void {
    const blocks: Set<BasicBlock> | undefined = method?.getCfg()?.getBlocks();
    if (!blocks) {
        assert.isDefined(blocks);
        return;
    }
    assertBlocksEqual(blocks, expectBlocks);
}

export function assertStmtsEqual(stmts: Stmt[], expectStmts: any[], assertPos: boolean = true): void {
    expect(stmts.length).toEqual(expectStmts.length);
    for (let i = 0; i < stmts.length; i++) {
        expect(stmts[i].toString()).toEqual(expectStmts[i].text);
        assert.isDefined(stmts[i].getCfg());

        if (expectStmts[i].originalText !== undefined) {
            expect(stmts[i].getOriginalText()?.replace(/\r\n/g, '\n')).toEqual(expectStmts[i].originalText);
        }
        if (expectStmts[i].originalPosition !== undefined) {
            const originalPosition = stmts[i].getOriginPositionInfo();
            const actualOriginalPosition = originalPosition === undefined ? undefined : [originalPosition.getLineNo(), originalPosition.getColNo()];
            expect(actualOriginalPosition).toEqual(expectStmts[i].originalPosition);
        }

        if (expectStmts[i].operandOriginalPositions === undefined) {
            continue;
        }
        if (!assertPos) {
            continue;
        }
        const operandOriginalPositions: any[] = [];
        for (const operand of stmts[i].getDefAndUses()) {
            const operandOriginalPosition = stmts[i].getOperandOriginalPosition(operand);
            if (operandOriginalPosition) {
                operandOriginalPositions.push([
                    operandOriginalPosition.getFirstLine(),
                    operandOriginalPosition.getFirstCol(),
                    operandOriginalPosition.getLastLine(),
                    operandOriginalPosition.getLastCol(),
                ]);
            } else {
                operandOriginalPositions.push(operandOriginalPosition);
            }
        }
        expect(operandOriginalPositions).toEqual(expectStmts[i].operandOriginalPositions);
    }
}

export function fullPosition2String(fullPosition: FullPosition): string {
    return `[[${fullPosition.getFirstLine()}, ${fullPosition.getFirstCol()}], [${fullPosition.getLastLine()}, ${fullPosition.getLastCol()}]]`;
}

export function fullPositionArray2String(fullPositions: FullPosition[]): string {
    let positions: string[] = [];
    fullPositions.forEach(position => positions.push(fullPosition2String(position)));
    return `[${positions.join(', ')}]`;
}

export function testBlocksClass(scene: Scene, filePath: string, className: string, expectBlocks: any, namespaceName?: string, isCheckOverload?: boolean): void {
    const arkFile = scene.getFiles().find(file => file.getName().endsWith(filePath));
    const arkClass = namespaceName
        ? arkFile?.getNamespaceWithName(namespaceName)?.getClassWithName(className)
        : arkFile?.getClasses().find(arkClass => arkClass.getName() === className);
    const classBlockMap = new Map<String, BasicBlock[]>();
    for (const block of expectBlocks.blocks) {
        classBlockMap.set(block.methodName, block.blocks);
    }
    // 1.Check class inheritance
    const heritageClasses = new Set();
    arkClass?.getAllHeritageClasses()?.forEach(heritageClass => {
        heritageClasses.add(heritageClass.getName());
    });
    expect(heritageClasses).toEqual(new Set(expectBlocks.heritageClasses));
    // 2.Check class fields
    const fieldOfClass = new Set();
    arkClass?.getFields()?.forEach(field => {
        fieldOfClass.add(field.getName());
    });
    expect(fieldOfClass).toEqual(new Set(expectBlocks.fields));
    // 3.Check class member functions
    arkClass?.getMethods()?.forEach(method => {
        const mapKey = isCheckOverload ? method.getSubSignature().toString() : method.getName();
        const classBlock = classBlockMap.get(mapKey);
        if (classBlock) {
            assertClassBlocksEqual(method, classBlock);
        }
    });
}
