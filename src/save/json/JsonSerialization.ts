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
    AliasType,
    AliasTypeSignature,
    AnnotationNamespaceType,
    AnnotationTypeQueryType,
    AnyType,
    ArkArrayRef,
    ArkAssignStmt,
    ArkAwaitExpr,
    ArkBody,
    ArkCastExpr,
    ArkCaughtExceptionRef,
    ArkClass,
    ArkConditionExpr,
    ArkDeleteExpr,
    ArkField,
    ArkFile,
    ArkIfStmt,
    ArkInstanceFieldRef,
    ArkInstanceInvokeExpr,
    ArkInstanceOfExpr,
    ArkInvokeStmt,
    ArkMethod,
    ArkNamespace,
    ArkNewArrayExpr,
    ArkNewExpr,
    ArkNormalBinopExpr,
    ArkParameterRef,
    ArkPhiExpr,
    ArkPtrInvokeExpr,
    ArkReturnStmt,
    ArkReturnVoidStmt,
    ArkStaticFieldRef,
    ArkStaticInvokeExpr,
    ArkThisRef,
    ArkThrowStmt,
    ArkTypeOfExpr,
    ArkUnopExpr,
    ArkYieldExpr,
    ArrayType,
    BasicBlock,
    BigIntType,
    BooleanType,
    Cfg,
    ClassSignature,
    ClassType,
    ClosureFieldRef,
    Constant,
    Decorator,
    EnumValueType,
    ExportInfo,
    FieldSignature,
    FileSignature,
    FunctionType,
    GenericType,
    GlobalRef,
    ImportInfo,
    IntersectionType,
    LexicalEnvType,
    LineColPosition,
    LiteralType,
    Local,
    MethodSignature,
    MethodSubSignature,
    NamespaceSignature,
    NeverType,
    NullType,
    NumberType,
    Scene,
    Stmt,
    StringType,
    TupleType,
    Type,
    UnclearReferenceType,
    UndefinedType,
    UnionType,
    UnknownType,
    Value,
    VoidType,
} from '../..';
import { MethodParameter } from '../../core/model/builder/ArkMethodBuilder';
import { ImportType } from '../../core/model/ArkImport';
import {
    AliasTypeSignatureDto,
    ArkFileDto,
    BasicBlockDto,
    CfgDto,
    ClassDto,
    ClassSignatureDto,
    ConstantDto,
    DecoratorDto,
    ExportInfoDto,
    FieldDto,
    FieldSignatureDto,
    FileSignatureDto,
    ImportInfoDto,
    LineColPositionDto,
    LocalDto,
    MethodBodyDto,
    MethodDto,
    MethodParameterDto,
    MethodSignatureDto,
    NamespaceDto,
    NamespaceSignatureDto,
    SceneDto,
    StmtDto,
    TypeDto,
    ValueDto,
    polymorphic,
} from './JsonDto';
import {
    ArkCxxCastExpr,
    ArkCxxDeleteArrayExpr,
    ArkCxxFolderExpr,
    ArkCxxInitArrayExpr,
    ArkCxxNewArrayExpr, ArkCxxNormalBinOpExpr,
    ArkNoExpectExpr,
    ArkCxxUnaryExpr,
    ArkTypeIdExpr,
} from '../../frontend/cppFrontend/base/Expr';
import {
    CxxCharType,
    CxxDoubleType,
    CxxFloatType,
    CxxIntType, CxxLongDoubleType,
    CxxLongLongType,
    CxxLongType,
    CxxShortType,
    CxxSizeTType, CxxWcharType, PointerType, ReferenceType, SmartPointerType, Thread, TypeInfo,
} from '../../frontend/cppFrontend/base/Type';

export function serializeArkScene(scene: Scene): SceneDto {
    return {
        files: scene.getFiles().map(f => serializeArkFile(f)),
        sdkFiles: scene.getSdkArkFiles().map(f => serializeArkFile(f)),
    };
}

export function serializeArkFile(file: ArkFile): ArkFileDto {
    return {
        signature: serializeFileSignature(file.getFileSignature()),
        namespaces: file.getNamespaces().map(ns => serializeNamespace(ns)),
        classes: file.getClasses().map(cls => serializeClass(cls)),
        importInfos: file.getImportInfos().map(info => serializeImportInfo(info)),
        exportInfos: file.getExportInfos().map(info => serializeExportInfo(info)),
    };
}

export function serializeNamespace(namespace: ArkNamespace): NamespaceDto {
    return {
        signature: serializeNamespaceSignature(namespace.getSignature()),
        classes: namespace.getClasses().map(cls => serializeClass(cls)),
        namespaces: namespace.getNamespaces().map(ns => serializeNamespace(ns)),
    };
}

export function serializeClass(clazz: ArkClass): ClassDto {
    return {
        signature: serializeClassSignature(clazz.getSignature()),
        modifiers: clazz.getModifiers(),
        decorators: clazz.getDecorators().map(decorator => serializeDecorator(decorator)),
        typeParameters: clazz.getGenericsTypes()?.map(type => serializeType(type)),
        category: clazz.getCategory(),
        superClassName: clazz.getSuperClassName(),
        implementedInterfaceNames: clazz.getImplementedInterfaceNames(),
        fields: clazz.getFields().map(field => serializeField(field)),
        methods: clazz.getMethods(true).map(method => serializeMethod(method)),
    };
}

export function serializeField(field: ArkField): FieldDto {
    return {
        signature: serializeFieldSignature(field.getSignature()),
        modifiers: field.getModifiers(),
        decorators: field.getDecorators().map(decorator => serializeDecorator(decorator)),
        questionToken: field.getQuestionToken(),
        exclamationToken: field.getExclamationToken(),
    };
}

export function serializeMethod(method: ArkMethod): MethodDto {
    const body = method.getBody();
    return {
        signature: serializeMethodSignature(method.getSignature()),
        modifiers: method.getModifiers(),
        decorators: method.getDecorators().map(decorator => serializeDecorator(decorator)),
        typeParameters: method.getGenericTypes()?.map(type => serializeType(type)),
        body: body && serializeMethodBody(body),
    };
}

export function serializeMethodBody(body: ArkBody): MethodBodyDto {
    return {
        locals: Array.from(body.getLocalsStorage().values()).map(local => serializeLocal(local)),
        cfg: serializeCfg(body.getCfg()),
    };
}

export function serializeMethodParameter(parameter: MethodParameter): MethodParameterDto {
    return {
        name: parameter.getName(),
        type: serializeType(parameter.getType()),
        isOptional: parameter.isOptional(),
        isRest: parameter.isRest(),
    };
}

export function serializeImportInfo(importInfo: ImportInfo): ImportInfoDto {
    const importTypeTag = importInfo.getImportTypeTag();
    let importTypeStr = '';
    if (importTypeTag === ImportType.TYPE_ALIAS_IMPORT) {
        importTypeStr = 'TypeAlias';
    } else if (importTypeTag === ImportType.EQUALS_IMPORT) {
        importTypeStr = 'EqualsImport';
    } else if (importTypeTag === ImportType.NAMESPACE_IMPORT) {
        importTypeStr = 'NamespaceImport';
    } else if (importTypeTag === ImportType.NAMED_IMPORTS_IMPORT) {
        importTypeStr = 'NamedImports';
    } else if (importTypeTag === ImportType.IDENTIFIER_IMPORT) {
        importTypeStr = 'Identifier';
    }
    return {
        importName: importInfo.getImportClauseName(),
        importType: importTypeStr,
        importFrom: importInfo.getFrom(),
        nameBeforeAs: importInfo.getNameBeforeAs(),
        modifiers: importInfo.getModifiers(),
    };
}

export function serializeExportInfo(exportInfo: ExportInfo): ExportInfoDto {
    return {
        exportName: exportInfo.getExportClauseName(),
        exportType: exportInfo.getExportClauseType(),
        exportFrom: exportInfo.getFrom(),
        nameBeforeAs: exportInfo.getNameBeforeAs(),
        modifiers: exportInfo.getModifiers(),
    };
}

export function serializeDecorator(decorator: Decorator): DecoratorDto {
    return {
        kind: decorator.getKind(),
    };
}

export function serializeLineColPosition(position: LineColPosition): LineColPositionDto {
    return {
        line: position.getLineNo(),
        col: position.getColNo(),
    };
}

export function serializeFileSignature(file: FileSignature): FileSignatureDto {
    return {
        projectName: file.getProjectName(),
        fileName: file.getFileName(),
    };
}

export function serializeNamespaceSignature(namespace: NamespaceSignature): NamespaceSignatureDto {
    const dns = namespace.getDeclaringNamespaceSignature() ?? undefined;
    return {
        name: namespace.getNamespaceName(),
        declaringFile: serializeFileSignature(namespace.getDeclaringFileSignature()),
        declaringNamespace: dns && serializeNamespaceSignature(dns),
    };
}

export function serializeClassSignature(clazz: ClassSignature): ClassSignatureDto {
    const dns = clazz.getDeclaringNamespaceSignature() ?? undefined;
    return {
        name: clazz.getClassName(),
        declaringFile: serializeFileSignature(clazz.getDeclaringFileSignature()),
        declaringNamespace: dns && serializeNamespaceSignature(dns),
    };
}

export function serializeFieldSignature(field: FieldSignature): FieldSignatureDto {
    const declaringSignature: ClassSignature | NamespaceSignature = field.getDeclaringSignature();
    let declaringClass;
    if (declaringSignature instanceof ClassSignature) {
        declaringClass = serializeClassSignature(declaringSignature);
    } else {
        declaringClass = serializeNamespaceSignature(declaringSignature);
    }
    return {
        declaringClass,
        name: field.getFieldName(),
        type: serializeType(field.getType()),
    };
}

export function serializeMethodSignature(method: MethodSignature): MethodSignatureDto {
    return {
        declaringClass: serializeClassSignature(method.getDeclaringClassSignature()),
        name: method.getMethodSubSignature().getMethodName(),
        parameters: method
            .getMethodSubSignature()
            .getParameters()
            .map(param => serializeMethodParameter(param)),
        returnType: serializeType(method.getReturnType()),
    };
}

export function serializeAliasTypeSignature(signature: AliasTypeSignature): AliasTypeSignatureDto {
    return {
        name: signature.getName(),
        method: serializeMethodSignature(signature.getDeclaringMethodSignature()),
    };
}

export function serializeCfg(cfg: Cfg): CfgDto {
    const blocks = Array.from(cfg.getBlocks()).map(block => serializeBasicBlock(block));

    // Sort blocks by their IDs for consistent output:
    blocks.sort((a, b) => a.id - b.id);

    // Check that block IDs match their indices in the array:
    blocks.forEach((block, index) => {
        if (block.id !== index) {
            console.warn(`Block ID ${block.id} does not match its index ${index} in serialized CFG blocks array`);
        }
    });

    return { blocks };
}

export function serializeBasicBlock(block: BasicBlock): BasicBlockDto {
    return {
        id: block.getId(),
        successors: block.getSuccessors().map(succ => succ.getId()),
        predecessors: block.getPredecessors().map(pred => pred.getId()),
        stmts: block.getStmts().map(stmt => serializeStmt(stmt)),
    };
}

export function serializeLocal(local: Local): LocalDto {
    return {
        name: local.getName(),
        type: serializeType(local.getType()),
    };
}

/** Dispatch entry: return a DTO when this handler matches `type`, otherwise `undefined` (try next). */
type TypeSerializerFn = (type: Type, active: WeakSet<object>) => TypeDto | undefined;

function trySerializeCxxSignType(type: Type): TypeDto | undefined {
    if (type instanceof CxxIntType) {
        return polymorphic('CxxIntType', { signType: type.getSignType().toString() });
    }
    if (type instanceof CxxShortType) {
        return polymorphic('CxxShortType', { signType: type.getSignType().toString() });
    }
    if (type instanceof CxxLongType) {
        return polymorphic('CxxLongType', { signType: type.getSignType().toString() });
    }
    if (type instanceof CxxLongLongType) {
        return polymorphic('CxxLongLongType', { signType: type.getSignType().toString() });
    }
    if (type instanceof CxxSizeTType) {
        return polymorphic('CxxSizeTType', { signType: type.getSignType().toString() });
    }
    return undefined;
}

function trySerializeCxxBitWidthType(type: Type): TypeDto | undefined {
    if (type instanceof CxxFloatType) {
        return polymorphic('CxxFloatType', { bitWidth: type.getBitWith() });
    }
    if (type instanceof CxxDoubleType) {
        return polymorphic('CxxDoubleType', { bitWidth: type.getBitWith() });
    }
    if (type instanceof CxxLongDoubleType) {
        return polymorphic('CxxLongDoubleType', { bitWidth: type.getBitWith() });
    }
    return undefined;
}

function serializeFunctionTypeDto(type: FunctionType, active: WeakSet<object>): TypeDto {
    if (type.getMethodSignature().getMethodSubSignature().getReturnType() === type) {
        // Recursive function type: avoid infinite recursion by stubbing return type.
        console.warn('Detected recursive function type, replacing return type with UnknownType');
        const sig = type.getMethodSignature();
        const sub = sig.getMethodSubSignature();
        const sig2 = new MethodSignature(
            sig.getDeclaringClassSigID(),
            new MethodSubSignature(sub.getMethodName(), sub.getParameters(), UnknownType.getInstance(), sub.isStatic()),
        );
        return polymorphic('FunctionType', {
            signature: serializeMethodSignature(sig2),
            typeParameters: type.getRealGenericTypes()?.map(t => serializeType(t, active)),
        });
    }
    return polymorphic('FunctionType', {
        signature: serializeMethodSignature(type.getMethodSignature()),
        typeParameters: type.getRealGenericTypes()?.map(t => serializeType(t, active)),
    });
}

const TYPE_SERIALIZERS: TypeSerializerFn[] = [
    (type, active) => (type instanceof AnyType ? polymorphic('AnyType', {}) : undefined),
    (type, active) => (type instanceof UnknownType ? polymorphic('UnknownType', {}) : undefined),
    (type, active) => (type instanceof VoidType ? polymorphic('VoidType', {}) : undefined),
    (type, active) => (type instanceof NeverType ? polymorphic('NeverType', {}) : undefined),
    (type, active) =>
        type instanceof UnionType
            ? polymorphic('UnionType', { types: type.getTypes().map(t => serializeType(t, active)) })
            : undefined,
    (type, active) =>
        type instanceof IntersectionType
            ? polymorphic('IntersectionType', { types: type.getTypes().map(t => serializeType(t, active)) })
            : undefined,
    (type, active) =>
        type instanceof TupleType
            ? polymorphic('TupleType', { types: type.getTypes().map(t => serializeType(t, active)) })
            : undefined,
    (type, active) => trySerializeCxxSignType(type),
    (type, active) => trySerializeCxxBitWidthType(type),
    (type, active) => (type instanceof CxxCharType ? polymorphic('CxxCharType', { text: type.toString() }) : undefined),
    (type, active) => (type instanceof CxxWcharType ? polymorphic('CxxWcharType', { text: type.toString() }) : undefined),
    (type, active) =>
        type instanceof PointerType
            ? polymorphic('PointerType', { baseType: serializeType(type.getBaseType(), active) })
            : undefined,
    (type, active) =>
        type instanceof SmartPointerType
            ? polymorphic('SmartPointerType', { baseType: serializeType(type.getBaseType(), active) })
            : undefined,
    (type, active) =>
        type instanceof ReferenceType
            ? polymorphic('ReferenceType', { baseType: serializeType(type.getBaseType(), active) })
            : undefined,
    (type, active) => (type instanceof Thread ? polymorphic('Thread', { text: type.toString() }) : undefined),
    (type, active) => (type instanceof TypeInfo ? polymorphic('TypeInfo', { name: type.toString() }) : undefined),
    (type, active) => (type instanceof BooleanType ? polymorphic('BooleanType', {}) : undefined),
    (type, active) => (type instanceof NumberType ? polymorphic('NumberType', {}) : undefined),
    (type, active) => (type instanceof BigIntType ? polymorphic('BigIntType', {}) : undefined),
    (type, active) => (type instanceof StringType ? polymorphic('StringType', {}) : undefined),
    (type, active) => (type instanceof NullType ? polymorphic('NullType', {}) : undefined),
    (type, active) => (type instanceof UndefinedType ? polymorphic('UndefinedType', {}) : undefined),
    (type, active) =>
        type instanceof LiteralType ? polymorphic('LiteralType', { literal: type.getLiteralName() }) : undefined,
    (type, active) =>
        type instanceof ClassType
            ? polymorphic('ClassType', {
                  signature: serializeClassSignature(type.getClassSignature()),
                  typeParameters: type.getRealGenericTypes()?.map(t => serializeType(t, active)),
              })
            : undefined,
    (type, active) => (type instanceof FunctionType ? serializeFunctionTypeDto(type, active) : undefined),
    (type, active) =>
        type instanceof ArrayType
            ? polymorphic('ArrayType', {
                  elementType: serializeType(type.getBaseType(), active),
                  dimensions: type.getDimension(),
              })
            : undefined,
    (type, active) =>
        type instanceof UnclearReferenceType
            ? polymorphic('UnclearReferenceType', {
                  name: type.getName(),
                  typeParameters: type.getRealGenericTypes()?.map(t => serializeType(t, active)),
              })
            : undefined,
    (type, active) =>
        type instanceof AliasType
            ? polymorphic('AliasType', {
                  name: type.getName(),
                  originalType: serializeType(type.getOriginalType(), active),
                  signature: serializeAliasTypeSignature(type.getSignature()),
              })
            : undefined,
    (type, active) => {
        if (!(type instanceof GenericType)) {
            return undefined;
        }
        const constraint = type.getConstraint();
        const defaultType = type.getDefaultType();
        return polymorphic('GenericType', {
            name: type.getName(),
            constraint: constraint && serializeType(constraint, active),
            defaultType: defaultType && serializeType(defaultType, active),
        });
    },
    (type, active) =>
        type instanceof AnnotationNamespaceType
            ? polymorphic('AnnotationNamespaceType', {
                  originType: type.getOriginType(),
                  namespaceSignature: serializeNamespaceSignature(type.getNamespaceSignature()),
              })
            : undefined,
    (type, active) =>
        type instanceof AnnotationTypeQueryType
            ? polymorphic('AnnotationTypeQueryType', { originType: type.getOriginType() })
            : undefined,
    (type, active) => {
        if (!(type instanceof LexicalEnvType)) {
            return undefined;
        }
        const m = type.getNestedMethod();
        const s = m.getMethodSubSignature();
        const sig = new MethodSignature(
            m.getDeclaringClassSigID(),
            new MethodSubSignature(s.getMethodName(), [], UnknownType.getInstance()),
        );
        return polymorphic('LexicalEnvType', {
            method: serializeMethodSignature(sig),
            closures: type.getClosures().map(closure => serializeLocal(closure)),
        });
    },
    (type, active) =>
        type instanceof EnumValueType
            ? polymorphic('EnumValueType', {
                  signature: serializeClassSignature(type.getFieldSignature().getDeclaringSignature() as ClassSignature),
                  name: type.getFieldSignature().getFieldName(),
              })
            : undefined,
];

export function serializeType(type: Type, activeTypeSerialization = new WeakSet<object>()): TypeDto {
    if (type === undefined) {
        throw new Error('Type is undefined');
    }
    if (activeTypeSerialization.has(type)) {
        return polymorphic('UnknownType', {});
    }
    activeTypeSerialization.add(type);

    for (const serialize of TYPE_SERIALIZERS) {
        const dto = serialize(type, activeTypeSerialization);
        if (dto !== undefined) {
            return dto;
        }
    }

    console.info(`Unhandled Type: ${type.constructor.name} (${type.toString()})`);
    return {
        kind: type.constructor.name,
        text: type.toString(),
    };
}

export function serializeConstant(constant: Constant): ConstantDto {
    let value = constant.getValue();
    if (constant.getType() instanceof NumberType) {
        value = Number(value).toString();
    }
    return {
        value,
        type: serializeType(constant.getType()),
    };
}

export function serializeValue(value: Value): ValueDto {
    if (value === undefined) {
        throw new Error('Value is undefined');
    }

    if (value instanceof Local) {
        return polymorphic('Local', serializeLocal(value));
    } else if (value instanceof Constant) {
        return polymorphic('Constant', serializeConstant(value));
    } else if (value instanceof ArkNewExpr) {
        return polymorphic('NewExpr', {
            classType: serializeType(value.getClassType()),
        });
    } else if (value instanceof ArkNewArrayExpr) {
        return polymorphic('NewArrayExpr', {
            elementType: serializeType(value.getBaseType()),
            size: serializeValue(value.getSize()),
        });
    } else if (value instanceof ArkDeleteExpr) {
        return polymorphic('DeleteExpr', {
            arg: serializeValue(value.getField()),
        });
    } else if (value instanceof ArkAwaitExpr) {
        return polymorphic('AwaitExpr', {
            arg: serializeValue(value.getPromise()),
        });
    } else if (value instanceof ArkYieldExpr) {
        return polymorphic('YieldExpr', {
            arg: serializeValue(value.getYieldValue()),
        });
    } else if (value instanceof ArkTypeOfExpr) {
        return polymorphic('TypeOfExpr', {
            arg: serializeValue(value.getOp()),
        });
    } else if (value instanceof ArkInstanceOfExpr) {
        return polymorphic('InstanceOfExpr', {
            arg: serializeValue(value.getOp()),
            checkType: serializeType(value.getCheckType()),
        });
    } else if (value instanceof ArkCastExpr) {
        return polymorphic('CastExpr', {
            arg: serializeValue(value.getOp()),
            type: serializeType(value.getType()),
        });
    } else if (value instanceof ArkPhiExpr) {
        const args = value.getArgs();
        const argToBlock = value.getArgToBlock();
        return polymorphic('PhiExpr', {
            args: args.map(arg => serializeValue(arg)),
            blocks: args.map(arg => argToBlock.get(arg)!.getId()),
            type: serializeType(value.getType()),
        });
    } else if (value instanceof ArkConditionExpr) {
        return polymorphic('ConditionExpr', {
            op: value.getOperator(),
            left: serializeValue(value.getOp1()),
            right: serializeValue(value.getOp2()),
            type: serializeType(value.getType()),
        });
    } else if (value instanceof ArkNormalBinopExpr) {
        return polymorphic('BinopExpr', {
            op: value.getOperator(),
            left: serializeValue(value.getOp1()),
            right: serializeValue(value.getOp2()),
        });
    } else if (value instanceof ArkUnopExpr) {
        return polymorphic('UnopExpr', {
            op: value.getOperator(),
            arg: serializeValue(value.getOp()),
        });
    } else if (value instanceof ArkInstanceInvokeExpr) {
        return polymorphic('InstanceCallExpr', {
            instance: serializeValue(value.getBase()),
            method: serializeMethodSignature(value.getMethodSignature()),
            args: value.getArgs().map(arg => serializeValue(arg)),
        });
    } else if (value instanceof ArkStaticInvokeExpr) {
        return polymorphic('StaticCallExpr', {
            method: serializeMethodSignature(value.getMethodSignature()),
            args: value.getArgs().map(arg => serializeValue(arg)),
        });
    } else if (value instanceof ArkPtrInvokeExpr) {
        return polymorphic('PtrCallExpr', {
            ptr: serializeValue(value.getFuncPtrLocal()),
            method: serializeMethodSignature(value.getMethodSignature()),
            args: value.getArgs().map(arg => serializeValue(arg)),
        });
    } else if (value instanceof ArkThisRef) {
        return polymorphic('ThisRef', {
            type: serializeType(value.getType()),
        });
    } else if (value instanceof ArkParameterRef) {
        return polymorphic('ParameterRef', {
            index: value.getIndex(),
            type: serializeType(value.getType()),
        });
    } else if (value instanceof ArkArrayRef) {
        return polymorphic('ArrayRef', {
            array: serializeValue(value.getBase()),
            index: serializeValue(value.getIndex()),
            type: serializeType(value.getType()),
        });
    } else if (value instanceof ArkCaughtExceptionRef) {
        return polymorphic('CaughtExceptionRef', {
            type: serializeType(value.getType()),
        });
    } else if (value instanceof GlobalRef) {
        const ref = value.getRef();
        return polymorphic('GlobalRef', {
            name: value.getName(),
            ref: ref ? serializeValue(ref) : null,
        });
    } else if (value instanceof ClosureFieldRef) {
        return polymorphic('ClosureFieldRef', {
            base: serializeLocal(value.getBase()),
            fieldName: value.getFieldName(),
            type: serializeType(value.getType()),
        });
    } else if (value instanceof ArkInstanceFieldRef) {
        return polymorphic('InstanceFieldRef', {
            instance: serializeValue(value.getBase()),
            field: serializeFieldSignature(value.getFieldSignature()),
        });
    } else if (value instanceof ArkStaticFieldRef) {
        return polymorphic('StaticFieldRef', {
            field: serializeFieldSignature(value.getFieldSignature()),
        });
    } else if (value instanceof ArkCxxDeleteArrayExpr) {
        return polymorphic('ArkCxxDeleteArrayExpr', {
            field: serializeValue(value.getField()),
            type: serializeType(value.getType()),
        });
    } else if (value instanceof ArkCxxNewArrayExpr) {
        return polymorphic('ArkCxxNewArrayExpr', {
            baseType: serializeType(value.getBaseType()),
            size: serializeValue(value.getSize()),
            elementsNumber: value.getElementsNumber(),
        });
    } else if (value instanceof ArkCxxInitArrayExpr) {
        return polymorphic('ArkCxxInitArrayExpr', {
            op: serializeValue(value.getOp()),
        });
    } else if (value instanceof ArkCxxUnaryExpr) {
        let op = value.getOp();
        if (op instanceof Type) {
            return polymorphic('ArkCxxUnaryExpr', {
                op: serializeType(op),
            });
        }
        return polymorphic('ArkCxxUnaryExpr', {
            op: serializeValue(op),
        });
    } else if (value instanceof ArkCxxCastExpr) {
        return polymorphic('ArkCxxCastExpr', {
            cxxCastType: value.getCxxCastType(),
        });
    } else if (value instanceof ArkTypeIdExpr) {
        return polymorphic('ArkTypeIdExpr', {
            op: serializeValue(value.getOp()),
        });
    } else if (value instanceof ArkNoExpectExpr) {
        return polymorphic('ArkNoExpectExpr', {
            op: serializeValue(value.getOp()),
        });
    } else if (value instanceof ArkCxxFolderExpr) {
        return polymorphic('ArkCxxFolderExpr', {
            arg: serializeValue(value.getArg()),
            op: value.getOp(),
        });
    } else if (value instanceof ArkCxxNormalBinOpExpr) {
        return polymorphic('ArkCxxNormalBinOpExpr', {
            op1: serializeValue(value.getOp1()),
            op2: serializeValue(value.getOp2()),
            type: serializeType(value.getType()),
            operator: value.getOperator(),
        });
    }

    // Fallback for unhandled value types
    console.info(`Unhandled Value: ${value.constructor.name} (${value.toString()})`);
    return {
        kind: value.constructor.name,
        text: value.toString(),
        type: serializeType(value.getType()),
    };
}

export function serializeStmt(stmt: Stmt): StmtDto {
    if (stmt instanceof ArkAssignStmt) {
        return polymorphic('AssignStmt', {
            left: serializeValue(stmt.getLeftOp()),
            right: serializeValue(stmt.getRightOp()),
        });
    } else if (stmt instanceof ArkInvokeStmt) {
        return polymorphic('CallStmt', {
            expr: serializeValue(stmt.getInvokeExpr()),
        });
    } else if (stmt instanceof ArkIfStmt) {
        return polymorphic('IfStmt', {
            condition: serializeValue(stmt.getConditionExpr()),
        });
    } else if (stmt instanceof ArkReturnVoidStmt) {
        return polymorphic('ReturnVoidStmt', {});
    } else if (stmt instanceof ArkReturnStmt) {
        return polymorphic('ReturnStmt', {
            arg: serializeValue(stmt.getOp()),
        });
    } else if (stmt instanceof ArkThrowStmt) {
        return polymorphic('ThrowStmt', {
            arg: serializeValue(stmt.getOp()),
        });
    }

    // Fallback for unhandled statement types
    console.info(`Unhandled Stmt: ${stmt.constructor.name} (${stmt.toString()})`);
    return {
        kind: stmt.constructor.name,
        text: stmt.toString(),
    };
}
