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

import { Constant } from '../../base/Constant';
import { Decorator } from '../../base/Decorator';
import {
    AbstractInvokeExpr,
    ArkConditionExpr,
    ArkInstanceInvokeExpr,
    ArkNewExpr,
    ArkNormalBinopExpr,
    ArkPtrInvokeExpr,
    ArkStaticInvokeExpr,
} from '../../base/Expr';
import { Local } from '../../base/Local';
import { ArkArrayRef, ArkInstanceFieldRef, ArkThisRef } from '../../base/Ref';
import { ArkAssignStmt, ArkInvokeStmt, Stmt } from '../../base/Stmt';
import { BooleanType, ClassType, FunctionType, Type } from '../../base/Type';
import { Value } from '../../base/Value';
import {
    BUILDER_DECORATOR,
    BUILDER_PARAM_DECORATOR,
    COMPONENT_BEHAVIOR,
    COMPONENT_BRANCH_FUNCTION,
    COMPONENT_CREATE_FUNCTION,
    COMPONENT_CUSTOMVIEW,
    COMPONENT_FOR_EACH,
    COMPONENT_IF,
    COMPONENT_IF_BRANCH,
    COMPONENT_LAZY_FOR_EACH,
    COMPONENT_POP_FUNCTION,
    COMPONENT_REPEAT,
    isEtsContainerComponent,
    SPECIAL_CONTAINER_COMPONENT,
} from '../../common/EtsConst';
import { ArkClass, ClassCategory } from '../../model/ArkClass';
import { ArkField } from '../../model/ArkField';
import { ArkMethod } from '../../model/ArkMethod';
import { ClassSignature, MethodSignature } from '../../model/ArkSignature';
import { Cfg } from '../Cfg';
import Logger, { LOG_MODULE_TYPE } from '../../../utils/logger';
import { ViewTree, ViewTreeNode } from '../ViewTree';
import { ModelUtils } from '../../common/ModelUtils';
import { Scene } from '../../../Scene';
import { TEMP_LOCAL_PREFIX } from '../../common/Const';
import { CompactMap } from '../../../utils/HighPerfUtils/CompactMap';

const logger = Logger.getLogger(LOG_MODULE_TYPE.ARKANALYZER, 'ViewTreeBuilder');
const COMPONENT_CREATE_FUNCTIONS: Set<string> = new Set([COMPONENT_CREATE_FUNCTION, COMPONENT_BRANCH_FUNCTION]);
const BEHAVIOR_PARSER_KEYS: Set<string> = new Set(['tabBar', 'navDestination', 'bindContextMenu', 'bindMenu', 'bindContentCover', 'bindSheet', 'bindPopup']);

function backtraceLocalInitValue(value: Local, visited: Set<Local> = new Set()): Local | Value {
    if (visited.has(value)) {
        return value;
    }
    visited.add(value);
    let stmt = value.getDeclaringStmt();
    if (stmt instanceof ArkAssignStmt) {
        let rightOp = stmt.getRightOp();
        if (rightOp instanceof Local) {
            return backtraceLocalInitValue(rightOp, visited);
        } else if (rightOp instanceof ArkArrayRef) {
            let base = rightOp.getBase();
            if (base instanceof Local) {
                return backtraceLocalInitValue(base, visited);
            }
            return rightOp;
        }
        return rightOp;
    }
    return value;
}

type ObjectLiteralMap = Map<ArkField, Value | ObjectLiteralMap>;

function parseObjectLiteral(objectLiteralCls: ArkClass | null, scene: Scene, visited: Set<ArkClass> = new Set()): ObjectLiteralMap {
    let map: ObjectLiteralMap = new Map();
    if (!objectLiteralCls || objectLiteralCls.getCategory() !== ClassCategory.OBJECT) {
        return map;
    }
    if (visited.has(objectLiteralCls)) {
        return map;
    }
    visited.add(objectLiteralCls);
    objectLiteralCls.getFields().forEach(field => {
        let stmts = field.getInitializer();
        if (stmts.length === 0) {
            return;
        }

        let assignStmt = stmts[stmts.length - 1];
        if (!(assignStmt instanceof ArkAssignStmt)) {
            return;
        }

        let value = assignStmt.getRightOp();
        if (value instanceof Local) {
            value = backtraceLocalInitValue(value);
        }

        map.set(field, value);
        if (value instanceof ArkNewExpr) {
            let subCls = ModelUtils.getArkClassInBuild(scene, value.getClassType());
            let childMap = parseObjectLiteral(subCls, scene, visited);
            if (childMap) {
                map.set(field, childMap);
            }
        }
    });

    return map;
}

class StateValuesUtils {
    private static cache: WeakMap<ArkClass, StateValuesUtils> = new WeakMap();
    // ObjectLiteral parse results are deterministic and cached permanently (WeakMap keyed by ArkClass).
    // Not cleared in endBuild() — safe while ArkClass fields are immutable. If incremental
    // builds ever mutate ArkClass fields, this cache must be invalidated accordingly.
    private static objectLiteralCache: WeakMap<ArkClass, ObjectLiteralMap> = new WeakMap();
    private static activeBuildCount: number = 0;
    private static usedInstances: Set<StateValuesUtils> = new Set();
    private declaringArkClass: ArkClass;
    private stmtStateCache: Map<Stmt, Set<ArkField>> = new Map();
    // Instance-level recursion guards — detect cycles within a single synchronous build.
    // Unlike the original per-call-chain `visitor` parameter, these are instance state, so they
    // assume single-threaded execution. If async/parallel builds are introduced in the future,
    // these must be replaced with per-call-chain visitors to avoid false-positive cycle detection.
    private computingStmts: Set<Stmt> = new Set();
    private computingMethods: Set<MethodSignature> = new Set();
    private methodStateCache: Map<MethodSignature, Set<ArkField>> = new Map();

    private constructor(declaringArkClass: ArkClass) {
        this.declaringArkClass = declaringArkClass;
    }

    public static getInstance(declaringArkClass: ArkClass): StateValuesUtils {
        let inst = StateValuesUtils.cache.get(declaringArkClass);
        if (!inst) {
            inst = new StateValuesUtils(declaringArkClass);
            StateValuesUtils.cache.set(declaringArkClass, inst);
        }
        if (StateValuesUtils.activeBuildCount > 0) {
            StateValuesUtils.usedInstances.add(inst);
        }
        return inst;
    }

    public static beginBuild(): void {
        StateValuesUtils.activeBuildCount++;
    }

    public static endBuild(): void {
        StateValuesUtils.activeBuildCount--;
        if (StateValuesUtils.activeBuildCount === 0) {
            for (const inst of StateValuesUtils.usedInstances) {
                inst.stmtStateCache.clear();
                inst.methodStateCache.clear();
            }
            StateValuesUtils.usedInstances.clear();
        }
    }

    public parseStmtUsesStateValues(stmt: Stmt, uses: Set<ArkField> = new Set(), wholeMethod: boolean = false): Set<ArkField> {
        const isCacheable = !wholeMethod;

        if (isCacheable) {
            const cached = this.stmtStateCache.get(stmt);
            if (cached) {
                for (const f of cached) {
                    uses.add(f);
                }
                return uses;
            }
        }

        if (this.computingStmts.has(stmt)) {
            return uses;
        }

        this.computingStmts.add(stmt);

        const targetUses = isCacheable ? new Set<ArkField>() : uses;

        try {
            let values = stmt.getUses();
            if (stmt instanceof ArkAssignStmt) {
                values.push(stmt.getLeftOp());
            }

            for (const v of values) {
                this.parseValueUsesStateValues(v, targetUses, wholeMethod);
            }
        } finally {
            this.computingStmts.delete(stmt);
        }

        if (isCacheable) {
            this.stmtStateCache.set(stmt, targetUses);
            for (const f of targetUses) {
                uses.add(f);
            }
        }

        return uses;
    }

    private objectLiteralMapUsedStateValues(uses: Set<ArkField>, map: ObjectLiteralMap): void {
        for (const [_, value] of map) {
            if (value instanceof ArkInstanceFieldRef) {
                this.parseValueUsesStateValues(value.getBase(), uses);
                let srcField = this.declaringArkClass.getFieldWithName(value.getFieldName());
                let decorators = srcField?.getStateDecorators();
                if (srcField && decorators && decorators.length > 0) {
                    uses.add(srcField);
                }
            } else if (value instanceof Map) {
                this.objectLiteralMapUsedStateValues(uses, value);
            } else if (value instanceof ArkNormalBinopExpr || value instanceof ArkConditionExpr) {
                this.parseValueUsesStateValues(value.getOp1(), uses);
                this.parseValueUsesStateValues(value.getOp2(), uses);
            } else {
                this.parseValueUsesStateValues(value, uses);
            }
        }
    }

    public parseObjectUsedStateValues(type: Type, uses: Set<ArkField> = new Set()): Set<ArkField> {
        if (!(type instanceof ClassType)) {
            return uses;
        }
        let cls = ModelUtils.getArkClassInBuild(this.declaringArkClass.getDeclaringArkFile().getScene(), type);
        let map = this.getObjectLiteralMap(cls);
        this.objectLiteralMapUsedStateValues(uses, map);
        return uses;
    }

    public static getCachedObjectLiteral(cls: ArkClass | null, scene: Scene): ObjectLiteralMap {
        if (!cls || cls.getCategory() !== ClassCategory.OBJECT) {
            return new Map();
        }
        let cached = StateValuesUtils.objectLiteralCache.get(cls);
        if (cached) {
            return cached;
        }
        let map = parseObjectLiteral(cls, scene);
        StateValuesUtils.objectLiteralCache.set(cls, map);
        return map;
    }

    private getObjectLiteralMap(cls: ArkClass | null): ObjectLiteralMap {
        return StateValuesUtils.getCachedObjectLiteral(cls, this.declaringArkClass.getDeclaringArkFile().getScene());
    }

    private parseMethodUsesStateValues(methodSignature: MethodSignature, uses: Set<ArkField>): void {
        const cached = this.methodStateCache.get(methodSignature);
        if (cached) {
            for (const f of cached) {
                uses.add(f);
            }
            return;
        }
        if (this.computingMethods.has(methodSignature)) {
            return;
        }
        this.computingMethods.add(methodSignature);
        const targetUses = new Set<ArkField>();
        try {
            this.collectMethodStateValues(methodSignature, targetUses);
        } finally {
            this.computingMethods.delete(methodSignature);
        }
        this.methodStateCache.set(methodSignature, targetUses);
        for (const f of targetUses) {
            uses.add(f);
        }
    }

    private collectMethodStateValues(methodSignature: MethodSignature, targetUses: Set<ArkField>): void {
        let method = this.declaringArkClass.getDeclaringArkFile().getScene().getMethod(methodSignature);
        if (!method) {
            return;
        }
        let stmts = method.getCfg()?.getStmts();
        if (!stmts) {
            return;
        }
        for (const stmt of stmts) {
            this.parseStmtUsesStateValues(stmt, targetUses, true);
        }
    }

    private parseValueUsesStateValues(v: Value, uses: Set<ArkField> = new Set(), wholeMethod: boolean = false): Set<ArkField> {
        if (v instanceof ArkInstanceFieldRef) {
            let field = this.declaringArkClass.getField(v.getFieldSignature());
            let decorators = field?.getStateDecorators();
            if (field && decorators && decorators.length > 0) {
                uses.add(field);
            }
        } else if (v instanceof ArkArrayRef) {
            this.parseValueUsesStateValues(v.getBase(), uses, wholeMethod);
            this.parseValueUsesStateValues(v.getIndex(), uses, wholeMethod);
        } else if (v instanceof ArkInstanceInvokeExpr) {
            this.parseValueUsesStateValues(v.getBase(), uses, wholeMethod);
            for (const arg of v.getArgs()) {
                this.parseValueUsesStateValues(arg, uses, wholeMethod);
            }
            this.parseMethodUsesStateValues(v.getMethodSignature(), uses);
        } else if (v instanceof ArkStaticInvokeExpr) {
            for (const arg of v.getArgs()) {
                this.parseValueUsesStateValues(arg, uses, wholeMethod);
            }
        } else if (v instanceof ArkPtrInvokeExpr) {
            this.parseValueUsesStateValues(v.getFuncPtrLocal(), uses, wholeMethod);
            for (const arg of v.getArgs()) {
                this.parseValueUsesStateValues(arg, uses, wholeMethod);
            }
        } else if (v instanceof ArkNormalBinopExpr || v instanceof ArkConditionExpr) {
            this.parseValueUsesStateValues(v.getOp1(), uses, wholeMethod);
            this.parseValueUsesStateValues(v.getOp2(), uses, wholeMethod);
        } else if (v instanceof Local) {
            this.parseLocalUsesStateValues(v, uses, wholeMethod);
        }

        return uses;
    }

    private parseLocalUsesStateValues(v: Local, uses: Set<ArkField>, wholeMethod: boolean): void {
        if (v.getName() === 'this') {
            return;
        }
        let type = v.getType();
        if (type instanceof FunctionType) {
            this.parseMethodUsesStateValues(type.getMethodSignature(), uses);
            return;
        }
        this.parseObjectUsedStateValues(type, uses);
        let declaringStmt = v.getDeclaringStmt();
        if (!wholeMethod && declaringStmt) {
            this.parseStmtUsesStateValues(declaringStmt, uses, wholeMethod);
        }
    }
}

enum ViewTreeNodeType {
    SystemComponent,
    CustomComponent,
    Builder,
    BuilderParam,
}

class ViewTreeNodeImpl implements ViewTreeNode {
    name: string;
    stmts: Map<string, [Stmt, (MethodSignature | ArkInstanceFieldRef | Constant)[]]>;
    attributes: Map<string, [Stmt, (MethodSignature | ArkInstanceFieldRef | Constant)[]]>;
    stateValues: Set<ArkField>;
    parent: ViewTreeNode | null;
    children: ViewTreeNodeImpl[];
    classSignature?: MethodSignature | ClassSignature | undefined;
    signature?: MethodSignature | ClassSignature | undefined;
    stateValuesTransfer?: Map<ArkField, ArkMethod | ArkField> | undefined;
    builderParam?: ArkField | undefined;
    builder?: MethodSignature | undefined;
    private type: ViewTreeNodeType;

    constructor(name: string) {
        this.name = name;
        this.attributes = new Map();
        this.stmts = this.attributes;
        this.stateValues = new Set();
        this.parent = null;
        this.children = [];
        this.type = ViewTreeNodeType.SystemComponent;
    }

    /**
     * Whether the node type is Builder.
     * @returns true: node is Builder, false others.
     */
    public isBuilder(): boolean {
        return this.type === ViewTreeNodeType.Builder;
    }

    /**
     * @internal
     */
    public isBuilderParam(): boolean {
        return this.type === ViewTreeNodeType.BuilderParam;
    }

    /**
     * Whether the node type is custom component.
     * @returns true: node is custom component, false others.
     */
    public isCustomComponent(): boolean {
        return this.type === ViewTreeNodeType.CustomComponent;
    }

    /**
     * walk node and node's children
     * @param selector Node selector function, return true skipping the follow-up nodes.
     * @returns
     *  - true: There are nodes that meet the selector.
     *  - false: does not exist.
     */
    public walk(selector: (item: ViewTreeNode) => boolean, visitor: Set<ViewTreeNode> = new Set()): boolean {
        if (visitor.has(this)) {
            return false;
        }

        let ret: boolean = selector(this);
        visitor.add(this);

        for (const child of this.children) {
            ret = ret || child.walk(selector, visitor);
            if (ret) {
                break;
            }
        }
        return ret;
    }

    public static createCustomComponent(): ViewTreeNodeImpl {
        let instance = new ViewTreeNodeImpl(COMPONENT_CUSTOMVIEW);
        instance.type = ViewTreeNodeType.CustomComponent;
        return instance;
    }

    public static createBuilderNode(): ViewTreeNodeImpl {
        let instance = new ViewTreeNodeImpl(BUILDER_DECORATOR);
        instance.type = ViewTreeNodeType.Builder;
        return instance;
    }

    public static createBuilderParamNode(): ViewTreeNodeImpl {
        let instance = new ViewTreeNodeImpl(BUILDER_PARAM_DECORATOR);
        instance.type = ViewTreeNodeType.BuilderParam;
        return instance;
    }
    public static createBehaviorNode(): ViewTreeNodeImpl {
        let instance = new ViewTreeNodeImpl(COMPONENT_BEHAVIOR);
        instance.type = ViewTreeNodeType.SystemComponent; // to check
        return instance;
    }
    public changeBuilderParam2BuilderNode(builder: ArkMethod): void {
        this.name = BUILDER_DECORATOR;
        this.type = ViewTreeNodeType.Builder;
        this.signature = builder.getSignature();
        this.classSignature = this.signature;
        if (ViewTreeImpl.isBuilding(builder.getSignature())) {
            return;
        }
        const root = builder.getViewTree()?.getRoot();
        if (root) {
            for (let child of root.children) {
                this.children.push(child as ViewTreeNodeImpl);
            }
        } else {
            logger.error(`ViewTree->changeBuilderParam2BuilderNode ${builder.getSignature().toString()} @Builder viewtree fail.`);
        }
    }

    public hasBuilderParam(): boolean {
        return this.walk(item => {
            return (item as ViewTreeNodeImpl).isBuilderParam();
        });
    }

    public clone(parent: ViewTreeNodeImpl, map: Map<ViewTreeNodeImpl, ViewTreeNodeImpl> = new Map()): ViewTreeNodeImpl {
        let newNode = new ViewTreeNodeImpl(this.name);
        newNode.attributes = this.attributes;
        newNode.stmts = newNode.attributes;
        newNode.stateValues = this.stateValues;
        newNode.parent = parent;
        newNode.type = this.type;
        newNode.signature = this.signature;
        newNode.classSignature = newNode.signature;
        newNode.builderParam = this.builderParam;
        newNode.builder = this.builder;
        map.set(this, newNode);

        for (const child of this.children) {
            if (map.has(child)) {
                newNode.children.push(map.get(child)!);
            } else {
                newNode.children.push(child.clone(newNode, map));
            }
        }

        return newNode;
    }

    public addStmt(local2Node: Map<Local, ViewTreeNodeImpl>, tree: ViewTreeImpl, stmt: Stmt): void {
        this.parseAttributes(local2Node, tree, stmt);
        if (this.name !== COMPONENT_FOR_EACH && this.name !== COMPONENT_LAZY_FOR_EACH) {
            this.parseStateValues(tree, stmt);
        }
    }

    private parseAttributes(local2Node: Map<Local, ViewTreeNodeImpl>, tree: ViewTreeImpl, stmt: Stmt): void {
        let expr: AbstractInvokeExpr | undefined;
        if (stmt instanceof ArkAssignStmt) {
            let op = stmt.getRightOp();
            if (op instanceof ArkInstanceInvokeExpr) {
                expr = op;
            } else if (op instanceof ArkStaticInvokeExpr) {
                expr = op;
            }
        } else if (stmt instanceof ArkInvokeStmt) {
            let invoke = stmt.getInvokeExpr();
            if (invoke instanceof ArkInstanceInvokeExpr) {
                expr = invoke;
            } else if (invoke instanceof ArkStaticInvokeExpr) {
                expr = invoke;
            }
        }
        if (expr) {
            let key = expr.getMethodSignature().getMethodSubSignature().getMethodName();
            let relationValues: (Constant | ArkInstanceFieldRef | MethodSignature)[] = [];
            for (const arg of expr.getArgs()) {
                if (arg instanceof Local) {
                    this.getBindValues(arg, relationValues);
                } else if (arg instanceof Constant) {
                    relationValues.push(arg);
                }
            }

            let builderNode: ViewTreeNodeImpl | undefined;
            if (BEHAVIOR_PARSER_KEYS.has(key) && expr instanceof ArkInstanceInvokeExpr) {
                let parseFn = tree.COMPONENT_BEHAVIOR_PARSERS.get(key);
                if (parseFn) {
                    builderNode = parseFn(local2Node, stmt, expr);
                }
            }
            if (builderNode) {
                // create a virtual node name 'Behavior' to hold the behaviorNode
                let behaviorNode = ViewTreeNodeImpl.createBehaviorNode();
                behaviorNode.attributes.set(key, [stmt, relationValues]);
                behaviorNode.parseStateValues(tree, stmt);
                behaviorNode.children.push(builderNode);
                builderNode.parent = behaviorNode;
                this.children.push(behaviorNode);
                behaviorNode.parent = this;
            }
            this.attributes.set(key, [stmt, relationValues]);
        }
    }

    private getBindValues(local: Local, relationValues: (Constant | ArkInstanceFieldRef | MethodSignature)[], visitor: Set<Local> = new Set()): void {
        if (visitor.has(local)) {
            return;
        }
        visitor.add(local);
        const stmt = local.getDeclaringStmt();
        if (!stmt) {
            let type = local.getType();
            if (type instanceof FunctionType) {
                relationValues.push(type.getMethodSignature());
            }
            return;
        }
        const stmtUses = stmt.getUses();
        for (let i = 0; i < stmtUses.length; i++) {
            const v = stmtUses[i];
            if (v instanceof Constant) {
                relationValues.push(v);
            } else if (v instanceof ArkInstanceFieldRef) {
                relationValues.push(v);
            } else if (v instanceof Local) {
                this.getBindValues(v, relationValues, visitor);
            }
        }
    }

    public parseStateValues(tree: ViewTreeImpl, stmt: Stmt): void {
        let stateValues: Set<ArkField> = StateValuesUtils.getInstance(tree.getDeclaringArkClass()).parseStmtUsesStateValues(stmt);
        stateValues.forEach(field => {
            this.stateValues.add(field);
            tree.addStateValue(field, this);
        }, this);
    }
}

class TreeNodeStack {
    protected root: ViewTreeNodeImpl | null = null;
    protected stack: ViewTreeNodeImpl[];

    constructor() {
        this.stack = [];
    }

    /**
     * @internal
     */
    public push(node: ViewTreeNodeImpl): void {
        let parent = this.getParent();
        node.parent = parent;
        this.stack.push(node);
        if (parent === null || parent === undefined) {
            this.root = node;
        } else {
            parent.children.push(node);
        }
    }

    /**
     * @internal
     */
    public pop(): void {
        this.stack.pop();
    }

    /**
     * @internal
     */
    public top(): ViewTreeNodeImpl | null {
        return this.isEmpty() ? null : this.stack[this.stack.length - 1];
    }

    /**
     * @internal
     */
    public isEmpty(): boolean {
        return this.stack.length === 0;
    }

    /**
     * @internal
     */
    public popAutomicComponent(name: string): void {
        if (this.isEmpty()) {
            return;
        }

        let node = this.stack[this.stack.length - 1];
        if (name !== node.name && !this.isContainer(node.name)) {
            this.stack.pop();
        }
    }

    /**
     * @internal
     */
    public popComponentExpect(name: string): TreeNodeStack {
        for (let i = this.stack.length - 1; i >= 0; i--) {
            if (this.stack[i].name !== name) {
                this.stack.pop();
            } else {
                break;
            }
        }
        return this;
    }

    private getParent(): ViewTreeNodeImpl | null {
        if (this.stack.length === 0) {
            return null;
        }

        let node = this.stack[this.stack.length - 1];
        if (!this.isContainer(node.name)) {
            this.stack.pop();
        }
        return this.stack[this.stack.length - 1];
    }

    protected isContainer(name: string): boolean {
        return isEtsContainerComponent(name) || SPECIAL_CONTAINER_COMPONENT.has(name) || name === BUILDER_DECORATOR;
    }
}

export class ViewTreeImpl extends TreeNodeStack implements ViewTree {
    private render: ArkMethod;
    private buildViewStatus: boolean;
    private stateValues: CompactMap<ArkField, Set<ViewTreeNode>>;
    private fieldTypes: CompactMap<string, Decorator | Type>;
    private containsBuilderParam: boolean = false;
    private static readonly buildingTrees: Set<MethodSignature | ClassSignature> = new Set();

    public static isBuilding(sig: MethodSignature | ClassSignature): boolean {
        return ViewTreeImpl.buildingTrees.has(sig);
    }

    public static beginBatchBuild(): void {
        StateValuesUtils.beginBuild();
    }

    public static endBatchBuild(): void {
        StateValuesUtils.endBuild();
    }

    /**
     * @internal
     */
    constructor(render: ArkMethod) {
        super();
        this.render = render;
        this.stateValues = new CompactMap();
        this.fieldTypes = new CompactMap();
        this.buildViewStatus = false;
    }

    /**
     * ViewTree root node.
     * @returns root node
     */
    public getRoot(): ViewTreeNode | null {
        this.buildViewTree();
        return this.root;
    }

    /**
     * Returns a snapshot copy of the state-variable map (field → controlling nodes). Each entry's
     * node set is copied as well, so mutating the returned map/sets does not affect this view tree.
     * Internal hot paths use {@link getStateValuesStorage}.
     */
    public getStateValues(): Map<ArkField, Set<ViewTreeNode>> {
        const view = new Map<ArkField, Set<ViewTreeNode>>();
        this.getStateValuesStorage().forEach((nodes, field) => view.set(field, new Set(nodes)));
        return view;
    }

    /** @internal */
    public getStateValuesStorage(): CompactMap<ArkField, Set<ViewTreeNode>> {
        this.buildViewTree();
        return this.stateValues;
    }

    /**
     * @deprecated Use {@link getStateValues} instead.
     */
    public isClassField(name: string): boolean {
        return this.fieldTypes.has(name);
    }

    /**
     * @deprecated Use {@link getStateValues} instead.
     */
    public getClassFieldType(name: string): Decorator | Type | undefined {
        return this.fieldTypes.get(name);
    }

    /**
     * @internal
     */
    private buildViewTree(): void {
        if (!this.render || this.isInitialized()) {
            return;
        }
        this.buildViewStatus = true;
        let sig: MethodSignature | ClassSignature;
        if (this.render.hasBuilderDecorator()) {
            sig = this.render.getSignature();
        } else {
            sig = this.render.getDeclaringArkClass().getSignature();
        }
        if (ViewTreeImpl.buildingTrees.has(sig)) {
            return;
        }
        ViewTreeImpl.buildingTrees.add(sig);
        StateValuesUtils.beginBuild();
        try {
            this.loadClasssFieldTypes();

            if (this.render.hasBuilderDecorator()) {
                let node = ViewTreeNodeImpl.createBuilderNode();
                node.signature = this.render.getSignature();
                node.classSignature = node.signature;
                this.push(node);
            }

            if (this.render.getCfg()) {
                this.buildViewTreeFromCfg(this.render.getCfg() as Cfg);
            }
        } catch (e) {
            logger.error(`ViewTree build failed for ${this.render.getSignature().toString()}: ${e instanceof Error ? e.message : String(e)}`);
        } finally {
            ViewTreeImpl.buildingTrees.delete(sig);
            StateValuesUtils.endBuild();
        }
    }

    /**
     * @internal
     */
    private isInitialized(): boolean {
        return this.root != null || this.buildViewStatus;
    }

    /**
     * @internal
     */
    public addStateValue(field: ArkField, node: ViewTreeNode): void {
        let nodes = this.stateValues.get(field);
        if (!nodes) {
            nodes = new Set();
            this.stateValues.set(field, nodes);
        }
        nodes.add(node);
    }

    /**
     * @internal
     */
    private isCreateFunc(name: string): boolean {
        return COMPONENT_CREATE_FUNCTIONS.has(name);
    }

    private loadClasssFieldTypes(): void {
        for (const field of this.render.getDeclaringArkClass().getFields()) {
            let decorators = field.getStateDecorators();
            if (decorators.length > 0) {
                if (decorators.length === 1) {
                    this.fieldTypes.set(field.getName(), decorators[0]);
                } else {
                    // TODO: 存在多个状态装饰器的情况如state和watch
                    this.fieldTypes.set(field.getName(), decorators[0]);
                }
            } else {
                this.fieldTypes.set(field.getName(), field.getSignature().getType());
            }
        }
    }

    /**
     * @internal
     */
    public getDeclaringArkClass(): ArkClass {
        return this.render.getDeclaringArkClass();
    }

    /**
     * @internal
     */
    private findMethod(methodSignature: MethodSignature): ArkMethod | null {
        let method = this.render.getDeclaringArkFile().getScene().getMethod(methodSignature);
        if (method) {
            return method;
        }

        // class
        method = this.getDeclaringArkClass().getMethod(methodSignature);
        if (method) {
            return method;
        }

        return this.findMethodWithName(methodSignature.getMethodSubSignature().getMethodName());
    }

    /**
     * @internal
     */
    private findMethodWithName(name: string): ArkMethod | null {
        let method = this.getDeclaringArkClass().getMethodWithName(name);
        if (method) {
            return method;
        }

        // namespace
        this.getDeclaringArkClass()
            .getDeclaringArkNamespace()
            ?.getAllMethodsUnderThisNamespace()
            .forEach(value => {
                if (value.getName() === name) {
                    method = value;
                }
            });
        if (method) {
            return method;
        }

        this.getDeclaringArkClass()
            .getDeclaringArkFile()
            .getAllNamespacesUnderThisFile()
            .forEach(namespace => {
                namespace.getAllMethodsUnderThisNamespace().forEach(value => {
                    if (value.getName() === name) {
                        method = value;
                    }
                });
            });
        return method;
    }

    /**
     * @internal
     */
    private findClass(classSignature: ClassSignature): ArkClass | null {
        return ModelUtils.getClass(this.render, classSignature);
    }

    private findBuilderMethod(value: Value): ArkMethod | undefined | null {
        let method: ArkMethod | undefined | null;
        if (value instanceof ArkInstanceFieldRef) {
            method = this.findMethodWithName(value.getFieldName());
        } else if (value instanceof ArkStaticInvokeExpr) {
            method = this.findMethod(value.getMethodSignature());
        } else if (value instanceof Local && value.getType() instanceof FunctionType) {
            method = this.findMethod((value.getType() as FunctionType).getMethodSignature());
        } else if (value instanceof Local) {
            method = this.findMethodWithName(value.getName());
        }
        if (method && !method.hasBuilderDecorator()) {
            method = this.findMethodInvokeBuilderMethod(method);
        }

        return method;
    }
    /**
     * @internal
     */
    private addBuilderNode(method: ArkMethod, shouldPush: boolean = true): ViewTreeNodeImpl {
        let builderSig = method.getSignature();
        if (ViewTreeImpl.buildingTrees.has(builderSig)) {
            let node = ViewTreeNodeImpl.createBuilderNode();
            node.signature = builderSig;
            node.classSignature = builderSig;
            if (shouldPush) {
                this.push(node);
                this.pop();
            }
            return node;
        }
        let builderViewTree = method.getViewTree();
        if (!builderViewTree || !builderViewTree.getRoot()) {
            logger.error(`ViewTree->addBuilderNode ${method.getSignature().toString()} build viewtree fail.`);
            // add empty node
            let node = ViewTreeNodeImpl.createBuilderNode();
            node.signature = method.getSignature();
            node.classSignature = node.signature;
            if (shouldPush) {
                this.push(node);
                this.pop();
            }
            return node;
        }

        let root = builderViewTree.getRoot() as ViewTreeNodeImpl;
        if (shouldPush) {
            this.push(root);
        }
        if (method.getDeclaringArkClass() === this.render.getDeclaringArkClass()) {
            for (const [field, nodes] of (builderViewTree as ViewTreeImpl).getStateValuesStorage()) {
                for (const node of nodes) {
                    this.addStateValue(field, node);
                }
            }
        }
        if (shouldPush) {
            this.pop();
        }
        return root;
    }

    /**
     * @internal
     */
    private addCustomComponentNode(cls: ArkClass, arg: Value | undefined, builder: ArkMethod | undefined): ViewTreeNodeImpl {
        let node = ViewTreeNodeImpl.createCustomComponent();
        node.signature = cls.getSignature();
        node.classSignature = node.signature;
        node.stateValuesTransfer = this.parseObjectLiteralExpr(cls, arg, builder);
        if (arg instanceof Local) {
            let stateValues = StateValuesUtils.getInstance(this.getDeclaringArkClass()).parseObjectUsedStateValues(arg.getType());
            stateValues.forEach(field => {
                node.stateValues.add(field);
                this.addStateValue(field, node);
            });
        }
        this.push(node);
        let clsSig = cls.getSignature();
        if (ViewTreeImpl.buildingTrees.has(clsSig)) {
            return node;
        }
        let componentViewTree = cls.getViewTree();
        if (!componentViewTree || !componentViewTree.getRoot()) {
            logger.error(`ViewTree->addCustomComponentNode ${cls.getSignature().toString()} build viewtree fail.`);
            return node;
        }
        let root = componentViewTree.getRoot() as ViewTreeNodeImpl;
        if ((componentViewTree as ViewTreeImpl).containsBuilderParam) {
            root = this.cloneBuilderParamNode(node, root);
        }
        node.children.push(root);

        return node;
    }

    /** CustomComponent leaf when ArkClass is gone; signature from Scene.customComponentMap. */
    private addCustomComponentStubNode(signature: ClassSignature): ViewTreeNodeImpl {
        const node = ViewTreeNodeImpl.createCustomComponent();
        node.signature = signature;
        node.classSignature = signature;
        this.push(node);
        return node;
    }

    private cloneBuilderParamNode(node: ViewTreeNodeImpl, root: ViewTreeNodeImpl): ViewTreeNodeImpl {
        root = root.clone(node);
        if (node.stateValuesTransfer) {
            root.walk(item => {
                let child = item as ViewTreeNodeImpl;
                if (!child.isBuilderParam() || !child.builderParam) {
                    return false;
                }
                let method = node.stateValuesTransfer?.get(child.builderParam) as ArkMethod;
                if (method) {
                    child.changeBuilderParam2BuilderNode(method);
                }

                return false;
            });
        }
        return root;
    }

    /**
     * @internal
     */
    private addBuilderParamNode(field: ArkField): ViewTreeNodeImpl {
        let node = ViewTreeNodeImpl.createBuilderParamNode();
        node.builderParam = field;
        this.containsBuilderParam = true;
        this.push(node);
        this.pop();

        return node;
    }

    /**
     * @internal
     */
    private addSystemComponentNode(name: string): ViewTreeNodeImpl {
        let node = new ViewTreeNodeImpl(name);
        this.push(node);

        return node;
    }

    private findMethodInvokeBuilderMethod(method: ArkMethod): ArkMethod | undefined {
        let stmts = method.getCfg()?.getStmts();
        if (!stmts) {
            return undefined;
        }
        for (const stmt of stmts) {
            let expr: AbstractInvokeExpr | undefined;

            if (stmt instanceof ArkInvokeStmt) {
                expr = stmt.getInvokeExpr();
            } else if (stmt instanceof ArkAssignStmt) {
                let rightOp = stmt.getRightOp();
                if (rightOp instanceof ArkInstanceInvokeExpr || rightOp instanceof ArkStaticInvokeExpr) {
                    expr = rightOp;
                }
            }

            if (expr === undefined) {
                continue;
            }

            let method = this.findMethod(expr.getMethodSignature());
            if (method?.hasBuilderDecorator()) {
                return method;
            }
        }
        return undefined;
    }

    private parseFieldInObjectLiteral(field: ArkField, cls: ArkClass, transferMap: Map<ArkField, ArkField | ArkMethod>): void {
        let dstField = cls.getFieldWithName(field.getName());
        if (dstField?.getStateDecorators().length === 0 && !dstField?.hasBuilderParamDecorator()) {
            return;
        }

        let stmts = field.getInitializer();
        if (stmts.length === 0) {
            return;
        }

        let assignStmt = stmts[stmts.length - 1];
        if (!(assignStmt instanceof ArkAssignStmt)) {
            return;
        }

        let value = assignStmt.getRightOp();
        if (value instanceof Local) {
            value = backtraceLocalInitValue(value);
        }
        if (dstField?.hasBuilderParamDecorator()) {
            let method = this.findBuilderMethod(value);
            if (method) {
                transferMap.set(dstField, method);
            }
        } else {
            let srcField: ArkField | undefined | null;
            if (value instanceof ArkInstanceFieldRef) {
                srcField = this.getDeclaringArkClass().getFieldWithName(value.getFieldName());
            }
            if (srcField && dstField) {
                transferMap.set(dstField, srcField);
            }
        }
    }

    private parseObjectLiteralExpr(cls: ArkClass, object: Value | undefined, builder: ArkMethod | undefined): Map<ArkField, ArkField | ArkMethod> | undefined {
        let transferMap: Map<ArkField, ArkField | ArkMethod> = new Map();
        if (object instanceof Local) {
            const objectType = object.getType();
            if (objectType instanceof ClassType) {
                let anonymousSig = objectType.getClassSignature();
                let anonymous = this.findClass(anonymousSig);
                anonymous?.getFields().forEach(field => {
                    this.parseFieldInObjectLiteral(field, cls, transferMap);
                });
            }
        }
        // If the builder exists, there will be a unique BuilderParam
        if (builder) {
            cls.getFields().forEach(value => {
                if (value.hasBuilderParamDecorator()) {
                    transferMap.set(value, builder);
                }
            });
        }

        if (transferMap.size === 0) {
            return undefined;
        }
        return transferMap;
    }

    private viewComponentCreationParser(name: string, stmt: Stmt, expr: AbstractInvokeExpr): ViewTreeNodeImpl | undefined {
        let temp = expr.getArg(0) as Local;
        let arg: Value | undefined;
        const tempUsedStmts = temp.getUsedStmts();
        for (let i = 0; i < tempUsedStmts.length; i++) {
            const usedStmt = tempUsedStmts[i];
            if (usedStmt instanceof ArkAssignStmt && usedStmt.getRightOp() instanceof ArkInstanceInvokeExpr) {
                const rightOp: ArkInstanceInvokeExpr = usedStmt.getRightOp() as ArkInstanceInvokeExpr;
                const methodName = rightOp.getMethodSignature().getMethodSubSignature().getMethodName();
                if (methodName === 'constructor') {
                    arg = rightOp.getArg(0);
                    break;
                }
            }
        }

        let builderMethod: ArkMethod | undefined;
        let builder = expr.getArg(1) as Local;
        if (builder) {
            let method = this.findMethod((builder.getType() as FunctionType).getMethodSignature());
            if (!method?.hasBuilderDecorator()) {
                method?.addDecorator(new Decorator(BUILDER_DECORATOR));
            }
            if (!method?.hasViewTree()) {
                method?.setViewTree(new ViewTreeImpl(method));
            }
            if (method) {
                builderMethod = method;
            }
        }

        let initValue = backtraceLocalInitValue(temp);
        if (!(initValue instanceof ArkNewExpr)) {
            return undefined;
        }
        const initValueType = initValue.getType();
        if (!(initValueType instanceof ClassType)) {
            return undefined;
        }

        let clsSignature = initValueType.getClassSignature();
        if (clsSignature) {
            let cls = this.findClass(clsSignature);
            if (cls && cls.hasComponentDecorator()) {
                return this.addCustomComponentNode(cls, arg, builderMethod);
            }
            // Providing module IR may be gone — look up custom component table.
            const stubSig = this.render.getDeclaringArkFile().getScene().getCustomComponent(clsSignature.getClassName());
            if (stubSig) {
                return this.addCustomComponentStubNode(stubSig);
            }
            logger.error(`ViewTree->viewComponentCreationParser not found class ${clsSignature.toString()}. ${stmt.toString()}`);
        }
        return undefined;
    }

    private waterFlowCreationParser(name: string, stmt: Stmt, expr: AbstractInvokeExpr): ViewTreeNodeImpl {
        let node = this.addSystemComponentNode(name);
        let object = expr.getArg(0);

        if (object instanceof Local) {
            const objectType = object.getType();
            if (objectType instanceof ClassType) {
                let anonymousSig = objectType.getClassSignature();
                let anonymous = this.findClass(anonymousSig);
                let footer = anonymous?.getFieldWithName('footer');
                if (!footer) {
                    return node;
                }
                let stmts = footer.getInitializer();
                let assignStmt = stmts[stmts.length - 1];
                if (!(assignStmt instanceof ArkAssignStmt)) {
                    return node;
                }

                let value = assignStmt.getRightOp();
                let method = this.findBuilderMethod(value);
                if (method?.hasBuilderDecorator()) {
                    return this.addBuilderNode(method);
                }
            }
        }
        return node;
    }

    private forEachCreationParser(name: string, stmt: Stmt, expr: AbstractInvokeExpr): ViewTreeNodeImpl {
        let node = this.addSystemComponentNode(name);
        let values = expr.getArg(0) as Local;
        let declaringStmt = values?.getDeclaringStmt();
        if (declaringStmt) {
            let stateValues = StateValuesUtils.getInstance(this.getDeclaringArkClass()).parseStmtUsesStateValues(declaringStmt);
            stateValues.forEach(field => {
                node.stateValues.add(field);
                this.addStateValue(field, node);
            });
        }

        let type = (expr.getArg(1) as Local).getType() as FunctionType;
        let method = this.findMethod(type.getMethodSignature());
        if (method && method.getCfg()) {
            this.buildViewTreeFromCfg(method.getCfg() as Cfg);
        }
        return node;
    }

    private repeatCreationParser(name: string, stmt: Stmt, expr: AbstractInvokeExpr): ViewTreeNodeImpl {
        let node = this.addSystemComponentNode(name);
        let arg = expr.getArg(0) as Local;
        let declaringStmt = arg?.getDeclaringStmt();
        if (declaringStmt) {
            let stateValues = StateValuesUtils.getInstance(this.getDeclaringArkClass()).parseStmtUsesStateValues(declaringStmt);
            stateValues.forEach(field => {
                node.stateValues.add(field);
                this.addStateValue(field, node);
            });
        }

        return node;
    }

    private ifBranchCreationParser(name: string, stmt: Stmt, expr: AbstractInvokeExpr): ViewTreeNodeImpl {
        this.popComponentExpect(COMPONENT_IF);
        return this.addSystemComponentNode(COMPONENT_IF_BRANCH);
    }

    private _createParsers: Map<string, (name: string, stmt: Stmt, expr: AbstractInvokeExpr) => ViewTreeNodeImpl | undefined> | null = null;
    private get COMPONENT_CREATE_PARSERS(): Map<string, (name: string, stmt: Stmt, expr: AbstractInvokeExpr) => ViewTreeNodeImpl | undefined> {
        if (!this._createParsers) {
            this._createParsers = new Map([
                ['ForEach.create', this.forEachCreationParser.bind(this)],
                ['LazyForEach.create', this.forEachCreationParser.bind(this)],
                ['Repeat.create', this.repeatCreationParser.bind(this)],
                ['View.create', this.viewComponentCreationParser.bind(this)],
                ['If.branch', this.ifBranchCreationParser.bind(this)],
                ['WaterFlow.create', this.waterFlowCreationParser.bind(this)],
            ]);
        }
        return this._createParsers;
    }
    private _behaviorParsers: Map<
        string,
        (local2Node: Map<Local, ViewTreeNodeImpl>, stmt: Stmt, expr: ArkInstanceInvokeExpr) => ViewTreeNodeImpl | undefined
    > | null = null;
    public get COMPONENT_BEHAVIOR_PARSERS(): Map<
        string,
        (local2Node: Map<Local, ViewTreeNodeImpl>, stmt: Stmt, expr: ArkInstanceInvokeExpr) => ViewTreeNodeImpl | undefined
    > {
        if (!this._behaviorParsers) {
            this._behaviorParsers = new Map([
                ['tabBar', this.tabBarComponentParser.bind(this)],
                ['navDestination', this.navDestinationComponentParser.bind(this)],
                ['bindContextMenu', this.bindContextMenuComponentParser.bind(this)],
                ['bindMenu', this.bindContextMenuComponentParser.bind(this)],
                ['bindContentCover', this.bindContentCoverComponentParser.bind(this)],
                ['bindSheet', this.bindContentCoverComponentParser.bind(this)],
                ['bindPopup', this.bindPopupComponentParser.bind(this)],
            ]);
        }
        return this._behaviorParsers;
    }
    private componentCreateParse(
        local2Node: Map<Local, ViewTreeNodeImpl>,
        componentName: string,
        methodName: string,
        stmt: Stmt,
        expr: ArkStaticInvokeExpr
    ): ViewTreeNodeImpl | undefined {
        let parserFn = this.COMPONENT_CREATE_PARSERS.get(`${componentName}.${methodName}`);
        if (parserFn) {
            let node = parserFn(componentName, stmt, expr);
            node?.addStmt(local2Node, this, stmt);
            return node;
        }
        this.popAutomicComponent(componentName);
        let node = this.addSystemComponentNode(componentName);
        node.addStmt(local2Node, this, stmt);
        return node;
    }

    private parseStaticInvokeExpr(
        local2Node: Map<Local, ViewTreeNodeImpl>,
        stmt: Stmt,
        expr: ArkStaticInvokeExpr,
        shouldPush: boolean = true
    ): ViewTreeNodeImpl | undefined {
        let methodSignature = expr.getMethodSignature();
        let method = this.findMethod(methodSignature);
        if (method?.hasBuilderDecorator()) {
            let node = this.addBuilderNode(method, shouldPush);
            node.parseStateValues(this, stmt);
            return node;
        }

        let name = methodSignature.getDeclaringClassSignature().getClassName();
        let methodName = methodSignature.getMethodSubSignature().getMethodName();

        if (this.isCreateFunc(methodName)) {
            return this.componentCreateParse(local2Node, name, methodName, stmt, expr);
        }

        let currentNode = this.top();
        if (name === currentNode?.name) {
            currentNode.addStmt(local2Node, this, stmt);
            if (methodName === COMPONENT_POP_FUNCTION) {
                this.pop();
            }
            return currentNode;
        } else if (name === COMPONENT_IF && methodName === COMPONENT_POP_FUNCTION) {
            this.popComponentExpect(COMPONENT_IF);
            this.pop();
        }
        return undefined;
    }

    /**
     * $temp4.margin({ top: 20 });
     * @param local2Node
     * @param stmt
     * @param expr
     * @param shouldPush
     */
    private parseInstanceInvokeExpr(
        local2Node: Map<Local, ViewTreeNodeImpl>,
        stmt: Stmt,
        expr: ArkInstanceInvokeExpr,
        shouldPush: boolean = true
    ): ViewTreeNodeImpl | undefined {
        let temp = expr.getBase();
        if (local2Node.has(temp)) {
            let component = local2Node.get(temp);
            if (component?.name === COMPONENT_REPEAT && expr.getMethodSignature().getMethodSubSignature().getMethodName() === 'each') {
                let arg = expr.getArg(0);
                let type = arg.getType();
                if (type instanceof FunctionType) {
                    let method = this.findMethod(type.getMethodSignature());
                    this.buildViewTreeFromCfg(method?.getCfg() as Cfg);
                }
                this.pop();
            } else {
                component?.addStmt(local2Node, this, stmt);
            }
            return component;
        }

        let name = expr.getBase().getName();
        if (name.startsWith(TEMP_LOCAL_PREFIX)) {
            let initValue = backtraceLocalInitValue(expr.getBase());
            if (initValue instanceof ArkThisRef) {
                name = 'this';
            }
        }

        let methodName = expr.getMethodSignature().getMethodSubSignature().getMethodName();
        let field = this.getDeclaringArkClass().getFieldWithName(methodName);
        if (name === 'this' && field?.hasBuilderParamDecorator()) {
            return this.addBuilderParamNode(field);
        }

        let method = this.findMethod(expr.getMethodSignature());
        if (name === 'this' && method?.hasBuilderDecorator()) {
            return this.addBuilderNode(method, shouldPush);
        }
        return undefined;
    }

    private parsePtrInvokeExpr(
        local2Node: Map<Local, ViewTreeNodeImpl>,
        stmt: Stmt,
        expr: ArkPtrInvokeExpr,
        shouldPush: boolean = true
    ): ViewTreeNodeImpl | undefined {
        let temp = expr.getFuncPtrLocal();
        if (temp instanceof Local && local2Node.has(temp)) {
            let component = local2Node.get(temp);
            if (component?.name === COMPONENT_REPEAT && expr.getMethodSignature().getMethodSubSignature().getMethodName() === 'each') {
                let arg = expr.getArg(0);
                let type = arg.getType();
                if (type instanceof FunctionType) {
                    let method = this.findMethod(type.getMethodSignature());
                    this.buildViewTreeFromCfg(method?.getCfg() as Cfg);
                }
                this.pop();
            } else {
                component?.addStmt(local2Node, this, stmt);
            }

            return component;
        } else if (temp instanceof ArkInstanceFieldRef) {
            let name = temp.getBase().getName();
            if (name.startsWith(TEMP_LOCAL_PREFIX)) {
                let initValue = backtraceLocalInitValue(temp.getBase());
                if (initValue instanceof ArkThisRef) {
                    name = 'this';
                }
            }

            let methodName = temp.getFieldName();
            let field = this.getDeclaringArkClass().getFieldWithName(methodName);
            if (name === 'this' && field?.hasBuilderParamDecorator()) {
                return this.addBuilderParamNode(field);
            }

            let method = this.findMethod(expr.getMethodSignature());
            if (name === 'this' && method?.hasBuilderDecorator()) {
                return this.addBuilderNode(method, shouldPush);
            }
        }
        return undefined;
    }

    /**
     * $temp3 = View.create($temp2);
     * $temp4 = View.pop();
     * $temp4.margin({ top: 20 });
     *
     * $temp2 = List.create();
     * $temp5 = $temp2.width('100%');
     * $temp6 = $temp5.height('100%');
     * $temp6.backgroundColor('#FFDCDCDC');
     * @param viewTree
     * @param local2Node
     * @param stmt
     * @returns
     */
    private parseAssignStmt(local2Node: Map<Local, ViewTreeNodeImpl>, stmt: ArkAssignStmt, shouldPush: boolean = true): void {
        let left = stmt.getLeftOp();
        let right = stmt.getRightOp();

        if (!(left instanceof Local)) {
            return;
        }
        let component: ViewTreeNodeImpl | undefined;
        if (right instanceof ArkStaticInvokeExpr) {
            component = this.parseStaticInvokeExpr(local2Node, stmt, right, shouldPush);
        } else if (right instanceof ArkInstanceInvokeExpr) {
            component = this.parseInstanceInvokeExpr(local2Node, stmt, right, shouldPush);
        } else if (right instanceof ArkPtrInvokeExpr) {
            component = this.parsePtrInvokeExpr(local2Node, stmt, right, shouldPush);
        }
        if (component) {
            local2Node.set(left, component);
        }
    }

    private parseInvokeStmt(local2Node: Map<Local, ViewTreeNodeImpl>, stmt: ArkInvokeStmt): void {
        let expr = stmt.getInvokeExpr();
        if (expr instanceof ArkStaticInvokeExpr) {
            this.parseStaticInvokeExpr(local2Node, stmt, expr);
        } else if (expr instanceof ArkInstanceInvokeExpr) {
            this.parseInstanceInvokeExpr(local2Node, stmt, expr);
        } else if (expr instanceof ArkPtrInvokeExpr) {
            this.parsePtrInvokeExpr(local2Node, stmt, expr);
        }
    }

    private buildViewTreeFromCfg(cfg: Cfg, local2Node: Map<Local, ViewTreeNodeImpl> = new Map()): void {
        if (!cfg) {
            return;
        }
        cfg.forEachBlock(block => {
            for (const stmt of block.getStmts()) {
                if (!(stmt instanceof ArkInvokeStmt || stmt instanceof ArkAssignStmt)) {
                    continue;
                }
                if (stmt instanceof ArkAssignStmt) {
                    this.parseAssignStmt(local2Node, stmt, false);
                } else if (stmt instanceof ArkInvokeStmt) {
                    this.parseInvokeStmt(local2Node, stmt);
                }
            }
        });
    }
    /**
     * Parses the 'tabBar' behavior binding.
     * Only supports extracting the argument when it is of type CustomBuilder.
     * Other argument types (e.g. string, Resource, TabBarOptions, SubTabBarStyle, BottomTabBarStyle, ComponentContent) are not handled.
     *
     * Supported signatures:
     *   - tabBar(options: string | Resource | CustomBuilder | TabBarOptions)
     *   - tabBar(value: SubTabBarStyle | BottomTabBarStyle) // API 9+
     *   - tabBar(content: ComponentContent | SubTabBarStyle | BottomTabBarStyle | string | Resource | CustomBuilder | TabBarOptions) // API 18+
     */
    private tabBarComponentParser(local2Node: Map<Local, ViewTreeNodeImpl>, stmt: Stmt, expr: ArkInstanceInvokeExpr): ViewTreeNodeImpl | undefined {
        // Only the first argument (index 0) is analyzed for CustomBuilder type
        return this.parseBehaviorComponent(local2Node, expr, 0);
    }

    /**
     * Parses the 'navDestination' behavior binding.
     * Supports extracting the 'builder' argument when it is of FunctionType.
     *
     * navDestination(builder: (name: string, param: unknown) => void)
     */
    private navDestinationComponentParser(local2Node: Map<Local, ViewTreeNodeImpl>, stmt: Stmt, expr: ArkInstanceInvokeExpr): ViewTreeNodeImpl | undefined {
        const args = expr.getArgs();
        const arg = args[0];
        const type = arg.getType();
        if (!(type instanceof FunctionType)) {
            return undefined;
        }
        return this.parseBehaviorComponent(local2Node, expr, 0);
    }
    /**
     * Parses the 'bindContextMenu' behavior binding for API 8 and API 12.
     * Only supports extracting the 'content' argument when it is of type CustomBuilder.
     * Other argument types (e.g. ResponseType, ContextMenuOptions) are not handled.
     *
     * Supported signatures:
     *   - bindContextMenu(content: CustomBuilder, responseType: ResponseType, options?: ContextMenuOptions): T   // API 8
     *   - bindContextMenu(isShown: boolean, content: CustomBuilder, options?: ContextMenuOptions): T             // API 12
     */
    private bindContextMenuComponentParser(local2Node: Map<Local, ViewTreeNodeImpl>, stmt: Stmt, expr: ArkInstanceInvokeExpr): ViewTreeNodeImpl | undefined {
        const args = expr.getArgs();
        const firstTypeID = args[0].getTypeID();
        const argIndex = firstTypeID === BooleanType.getInstanceID() ? 1 : 0;
        return this.parseBehaviorComponent(local2Node, expr, argIndex);
    }
    /**
     * Parses the 'bindContentCover' behavior binding.
     * Only supports extracting the CustomBuilder argument from the second parameter.
     * Other ContentCoverOptions properties are not handled.
     *
     * bindContentCover(isShow: boolean, builder: CustomBuilder, options?: ContentCoverOptions): T
     */
    private bindContentCoverComponentParser(local2Node: Map<Local, ViewTreeNodeImpl>, stmt: Stmt, expr: ArkInstanceInvokeExpr): ViewTreeNodeImpl | undefined {
        return this.parseBehaviorComponent(local2Node, expr, 1);
    }

    /**
     * Parses the 'bindPopup' behavior binding.
     * Only supports extracting the 'builder' field from CustomPopupOptions (custom popup content).
     * Other PopupOptions properties are not supported yet.
     *
     * bindPopup(show: boolean, popup: PopupOptions | CustomPopupOptions): T
     */
    private bindPopupComponentParser(local2Node: Map<Local, ViewTreeNodeImpl>, stmt: Stmt, expr: ArkInstanceInvokeExpr): ViewTreeNodeImpl | undefined {
        return this.parseBehaviorComponent(local2Node, expr, 1, 'builder');
    }

    private parseBehaviorComponent(
        local2Node: Map<Local, ViewTreeNodeImpl>,
        expr: ArkInstanceInvokeExpr,
        argIndex: number,
        builderFieldName?: string
    ): ViewTreeNodeImpl | undefined {
        const args = expr.getArgs();
        const arg = args[argIndex];
        const local = arg as Local;

        // Prefer to return existing node
        if (local2Node.has(local)) {
            const node = local2Node.get(local);
            return node;
        }

        const type = arg.getType();

        // Normal ‘Builder’ parsing
        if (!builderFieldName) {
            if (type instanceof FunctionType) {
                const method = this.findMethod(type.getMethodSignature());
                if (method && method.hasBuilderDecorator()) {
                    const builderNode = this.addBuilderNode(method, false);
                    local2Node.set(local, builderNode);
                    return builderNode;
                }
            }
        } else {
            // Complex builder field parsing (e.g. 'builder' field in ‘bindPopup’)
            if (type instanceof ClassType && builderFieldName) {
                return this.parseBuilderFieldNode(local, type, builderFieldName, local2Node);
            }
        }
        return undefined;
    }

    private parseBuilderFieldNode(
        local: Local,
        type: ClassType,
        builderFieldName: string,
        local2Node: Map<Local, ViewTreeNodeImpl>
    ): ViewTreeNodeImpl | undefined {
        const cls = this.findClass(type.getClassSignature());
        if (!cls) {
            return undefined;
        }
        const field = cls.getFieldWithName(builderFieldName);
        if (!field) {
            return undefined;
        }
        const map = StateValuesUtils.getCachedObjectLiteral(cls, this.getDeclaringArkClass().getDeclaringArkFile().getScene());
        const builderValue = map.get(field);
        if (!(builderValue instanceof ArkInstanceFieldRef)) {
            return undefined;
        }
        const builder_type = builderValue.getType();
        if (!(builder_type instanceof FunctionType)) {
            return undefined;
        }
        const method = this.findMethod(builder_type.getMethodSignature());
        if (method && method.hasBuilderDecorator()) {
            const builderNode = this.addBuilderNode(method, false);
            local2Node.set(local, builderNode);
            return builderNode;
        }
        return undefined;
    }
}

export function buildViewTree(render: ArkMethod): ViewTree {
    return new ViewTreeImpl(render);
}
