/*
 * Copyright (c) 2024-2026 Huawei Device Co., Ltd.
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

import ts, { HeritageClause, ParameterDeclaration, TypeNode, TypeParameterDeclaration } from 'ohos-typescript';
import {
    AliasType,
    ArrayType,
    ClassType,
    FunctionType,
    GenericType,
    IntersectionType,
    TupleType,
    Type,
    UnclearReferenceType,
    UnionType,
    UnknownType,
    internChild,
    resolveChild,
} from '../../base/Type';
import { TypeInference } from '../../common/TypeInference';
import { ArkField } from '../ArkField';
import Logger, { LOG_MODULE_TYPE } from '../../../utils/logger';
import { ArkClass } from '../ArkClass';
import { ArkMethod } from '../ArkMethod';
import { Decorator } from '../../base/Decorator';
import { CompactSet } from '../../../utils/HighPerfUtils/CompactSet';
import { ArrayBindingPatternParameter, buildArkMethodFromArkClass, MethodParameter, ObjectBindingPatternParameter } from './ArkMethodBuilder';
import { buildNormalArkClassFromArkMethod } from './ArkClassBuilder';
import { Builtin } from '../../common/Builtin';
import { modifierKind2Enum } from '../ArkBaseModel';
import { ArkValueTransformer } from '../../common/ArkValueTransformer';
import { KeyofTypeExpr, TypeQueryExpr } from '../../base/TypeExpr';
import {
    ANY_KEYWORD,
    BIGINT_KEYWORD,
    BOOLEAN_KEYWORD,
    NEVER_KEYWORD,
    NULL_KEYWORD,
    NUMBER_KEYWORD,
    STRING_KEYWORD,
    THIS_NAME,
    UNDEFINED_KEYWORD,
    VOID_KEYWORD,
} from '../../common/TSConst';
import { ArkSignatureBuilder } from './ArkSignatureBuilder';
import { ArkInstanceFieldRef } from '../../base/Ref';
import { Local } from '../../base/Local';
import { Value } from '../../base/Value';
import { FullPosition } from '../../base/Position';

const logger = Logger.getLogger(LOG_MODULE_TYPE.ARKANALYZER, 'builderUtils');

import { cloneText } from '../../common/StringUtils';
import { FieldSignature } from '../ArkSignature';

export function handleQualifiedName(node: ts.QualifiedName): string {
    let right = cloneText((node.right as ts.Identifier).text);
    let left: string = '';
    if (node.left.kind === ts.SyntaxKind.Identifier) {
        left = cloneText((node.left as ts.Identifier).text);
    } else if (node.left.kind === ts.SyntaxKind.QualifiedName) {
        left = handleQualifiedName(node.left as ts.QualifiedName);
    }
    let qualifiedName = left + '.' + right;
    return qualifiedName;
}

export function handlePropertyAccessExpression(node: ts.PropertyAccessExpression): string {
    let right = cloneText((node.name as ts.Identifier).text);
    let left: string = '';
    if (ts.SyntaxKind[node.expression.kind] === 'Identifier') {
        left = cloneText((node.expression as ts.Identifier).text);
    } else if (ts.isStringLiteral(node.expression)) {
        left = cloneText(node.expression.text);
    } else if (ts.isPropertyAccessExpression(node.expression)) {
        left = handlePropertyAccessExpression(node.expression as ts.PropertyAccessExpression);
    }
    let propertyAccessExpressionName = left + '.' + right;
    return propertyAccessExpressionName;
}

export function buildDecorators(node: ts.Node, sourceFile: ts.SourceFile): CompactSet<Decorator> {
    const decorators = new CompactSet<Decorator>();
    for (const decoratorNode of ts.getAllDecorators(node)) {
        let decorator = parseDecorator(decoratorNode);
        if (decorator) {
            decorator.setContent(cloneText(decoratorNode.expression.getText(sourceFile)));
            decorators.add(decorator);
        }
    }
    return decorators;
}

export function parseDecorator(node: ts.Decorator): Decorator | undefined {
    if (!node.expression) {
        return undefined;
    }

    let expression = node.expression;
    if (ts.isIdentifier(expression)) {
        return new Decorator(cloneText(expression.text));
    }
    if (!ts.isCallExpression(expression) || !ts.isIdentifier(expression.expression)) {
        return undefined;
    }

    let decorator = new Decorator(cloneText(expression.expression.text));

    if (expression.arguments.length > 0) {
        const arg = expression.arguments[0];
        if (ts.isArrowFunction(arg) && ts.isIdentifier(arg.body)) {
            decorator.setParam(cloneText(arg.body.text));
        }
    }

    return decorator;
}

export function buildModifiers(node: ts.Node): number {
    let modifiers: number = 0;

    if (ts.canHaveModifiers(node)) {
        const nodeModifiers = ts.getModifiers(node);
        if (nodeModifiers) {
            for (const modifier of nodeModifiers) {
                modifiers |= modifierKind2Enum(modifier.kind);
            }
        }
    }

    return modifiers;
}

export function buildHeritageClauses(heritageClauses: ts.NodeArray<HeritageClause> | undefined, sourceFile: ts.SourceFile): Map<string, string> {
    let heritageClausesMap: Map<string, string> = new Map<string, string>();
    heritageClauses?.forEach(heritageClause => {
        heritageClause.types.forEach(type => {
            let heritageClauseName: string = '';
            if (type.typeArguments) {
                heritageClauseName = cloneText(type.getText(sourceFile));
            } else if (ts.isIdentifier(type.expression)) {
                heritageClauseName = cloneText((type.expression as ts.Identifier).text);
            } else if (ts.isPropertyAccessExpression(type.expression)) {
                heritageClauseName = handlePropertyAccessExpression(type.expression);
            } else {
                heritageClauseName = cloneText(type.getText(sourceFile));
            }
            heritageClausesMap.set(heritageClauseName, ts.SyntaxKind[heritageClause.token]);
        });
    });
    return heritageClausesMap;
}

export function buildTypeParameters(
    typeParameters: ts.NodeArray<TypeParameterDeclaration>,
    sourceFile: ts.SourceFile,
    arkInstance: ArkMethod | ArkClass
): GenericType[] {
    const genericTypes = new Array<GenericType>(typeParameters.length);
    let index = 0;
    if (arkInstance instanceof ArkMethod) {
        const len = arkInstance.getDeclaringArkClass().getGenericsTypeIDs()?.length;
        if (len) {
            index = len;
        }
    }
    for (let i = 0; i < typeParameters.length; i++) {
        const typeParameter = typeParameters[i];
        const genericTypeID = tsNode2Type(typeParameter, sourceFile, arkInstance, index++);
        genericTypes[i] = resolveChild(genericTypeID) as GenericType;

        if (typeParameter.modifiers) {
            logger.warn('This typeparameter has modifiers.');
        }

        if (typeParameter.expression) {
            logger.warn('This typeparameter has expression.');
        }
    }
    return genericTypes;
}

function buildObjectBindingPatternParam(methodParameter: MethodParameter, paramNameNode: ts.ObjectBindingPattern): void {
    methodParameter.setName('ObjectBindingPattern');
    let elements: ObjectBindingPatternParameter[] = [];
    paramNameNode.elements.forEach(element => {
        let paraElement = new ObjectBindingPatternParameter();
        if (element.propertyName) {
            if (ts.isIdentifier(element.propertyName)) {
                paraElement.setPropertyName(cloneText(element.propertyName.text));
            } else {
                logger.warn('New propertyName of ObjectBindingPattern found, please contact developers to support this!');
            }
        }

        if (element.name) {
            if (ts.isIdentifier(element.name)) {
                paraElement.setName(cloneText(element.name.text));
            } else {
                logger.warn('New name of ObjectBindingPattern found, please contact developers to support this!');
            }
        }

        if (element.initializer) {
            logger.warn('TODO: support ObjectBindingPattern initializer.');
        }

        if (element.dotDotDotToken) {
            paraElement.setOptional(true);
        }
        elements.push(paraElement);
    });
    methodParameter.setObjElements(elements);
}

function buildBindingElementOfBindingPatternParam(element: ts.BindingElement, paraElement: ArrayBindingPatternParameter): void {
    if (element.propertyName) {
        if (ts.isIdentifier(element.propertyName)) {
            paraElement.setPropertyName(cloneText(element.propertyName.text));
        } else {
            logger.warn('New propertyName of ArrayBindingPattern found, please contact developers to support this!');
        }
    }

    if (element.name) {
        if (ts.isIdentifier(element.name)) {
            paraElement.setName(cloneText(element.name.text));
        } else {
            logger.warn('New name of ArrayBindingPattern found, please contact developers to support this!');
        }
    }

    if (element.initializer) {
        logger.warn('TODO: support ArrayBindingPattern initializer.');
    }

    if (element.dotDotDotToken) {
        paraElement.setOptional(true);
    }
}

function buildArrayBindingPatternParam(methodParameter: MethodParameter, paramNameNode: ts.ArrayBindingPattern): void {
    methodParameter.setName('ArrayBindingPattern');
    let elements: ArrayBindingPatternParameter[] = [];
    paramNameNode.elements.forEach(element => {
        let paraElement = new ArrayBindingPatternParameter();
        if (ts.isBindingElement(element)) {
            buildBindingElementOfBindingPatternParam(element, paraElement);
        } else if (ts.isOmittedExpression(element)) {
            logger.warn('TODO: support OmittedExpression for ArrayBindingPattern parameter name.');
        }
        elements.push(paraElement);
    });
    methodParameter.setArrayElements(elements);
}

export function buildParameters(
    params: ts.NodeArray<ParameterDeclaration>,
    arkInstance: ArkMethod | ArkField,
    sourceFile: ts.SourceFile,
    paramsPosition: Map<string, FullPosition>
): MethodParameter[] {
    const parameters = new Array<MethodParameter>(params.length);
    for (let i = 0; i < params.length; i++) {
        const parameter = params[i];
        const methodParameter = new MethodParameter();

        // name
        if (ts.isIdentifier(parameter.name)) {
            methodParameter.setName(cloneText(parameter.name.text));
            paramsPosition.set(cloneText(parameter.name.text), FullPosition.buildFromNode(parameter.name, sourceFile));
        } else if (ts.isObjectBindingPattern(parameter.name)) {
            buildObjectBindingPatternParam(methodParameter, parameter.name);
            paramsPosition.set('ObjectBindingPattern', FullPosition.buildFromNode(parameter.name, sourceFile));
        } else if (ts.isArrayBindingPattern(parameter.name)) {
            buildArrayBindingPatternParam(methodParameter, parameter.name);
            paramsPosition.set('ArrayBindingPattern', FullPosition.buildFromNode(parameter.name, sourceFile));
        } else {
            logger.warn('Parameter name is not identifier, ObjectBindingPattern nor ArrayBindingPattern, please contact developers to support this!');
        }

        // questionToken
        if (parameter.questionToken) {
            methodParameter.setOptional(true);
        }

        // type
        if (parameter.type) {
            methodParameter.setTypeID(buildGenericType(tsNode2Type(parameter.type, sourceFile, arkInstance), arkInstance));
        } else {
            methodParameter.setTypeID(UnknownType.getInstanceID());
        }

        // initializer
        if (parameter.initializer) {
            // For param with initializer, it is actually optional param. The cfgBuilder will do the last initializer things.
            methodParameter.setOptional(true);
        }

        // dotDotDotToken
        if (parameter.dotDotDotToken) {
            methodParameter.setRestFlag(true);
        }

        parameters[i] = methodParameter;
    }
    return parameters;
}

function resolveGenericTypeID(arkInstance: ArkMethod | ArkField | AliasType, typeName: string): number | undefined {
    if (arkInstance instanceof AliasType) {
        return arkInstance.getGenericTypeIDWithName(typeName);
    }
    let gTypeID = arkInstance instanceof ArkMethod ? arkInstance.getGenericTypeIDWithName(typeName) : undefined;
    if (!gTypeID) {
        gTypeID = arkInstance.getDeclaringArkClass().getGenericTypeIDWithName(typeName);
    }
    return gTypeID;
}

function replaceUnclearGenericType(urType: UnclearReferenceType, arkInstance: ArkMethod | ArkField | AliasType): number {
    const typeName = urType.getName();
    const gTypeID = resolveGenericTypeID(arkInstance, typeName);
    if (gTypeID) {
        return gTypeID;
    }
    const realGenericTypes = urType.getRealGenericTypes();
    const realGenericTypeIDs = urType.getRealGenericTypeIDs();
    if (realGenericTypes === undefined || realGenericTypeIDs === undefined || realGenericTypes.length !== realGenericTypeIDs.length) {
        return internChild(urType);
    }
    for (let i = 0; i < realGenericTypes.length; i++) {
        const mayType = realGenericTypes[i];
        if (mayType instanceof UnclearReferenceType) {
            realGenericTypeIDs[i] = replaceUnclearGenericType(mayType, arkInstance);
        }
    }
    return UnclearReferenceType.getOrCreate(typeName, realGenericTypeIDs);
}

export function buildGenericType(typeID: number, arkInstance: ArkMethod | ArkField | AliasType): number {
    const type = resolveChild(typeID);
    if (type instanceof UnclearReferenceType) {
        return replaceUnclearGenericType(type, arkInstance);
    }
    if (type instanceof ClassType && arkInstance instanceof AliasType) {
        return ClassType.getOrCreate(type.getClassSignature(), arkInstance.getGenericTypeIDs());
    }
    if (type instanceof UnionType || type instanceof TupleType) {
        const members = type.getTypes();
        const memberIDs: number[] = type.getTypeIDs();
        for (let i = 0; i < members.length; i++) {
            const mayType = members[i];
            if (mayType instanceof UnclearReferenceType) {
                memberIDs[i] = replaceUnclearGenericType(mayType, arkInstance);
            }
        }
        return type instanceof UnionType
            ? UnionType.getOrCreate(memberIDs, type.getCurrTypeID())
            : TupleType.getOrCreate(memberIDs, type.getReadonlyFlag());
    }
    if (type instanceof ArrayType) {
        const baseType = type.getBaseType();
        if (baseType instanceof UnclearReferenceType) {
            return ArrayType.getOrCreate(replaceUnclearGenericType(baseType, arkInstance), type.getDimension(), type.getReadonlyFlag());
        }
        return typeID;
    }
    if (type instanceof FunctionType) {
        const returnType = type.getMethodSignature().getReturnType();
        if (returnType instanceof UnclearReferenceType) {
            type.getMethodSignature().getMethodSubSignature().setReturnTypeID(replaceUnclearGenericType(returnType, arkInstance));
        }
        return typeID;
    }
    return typeID;
}

export function buildReturnType(node: TypeNode, sourceFile: ts.SourceFile, method: ArkMethod): number {
    if (node.kind === ts.SyntaxKind.ThisType) {
        return ClassType.getOrCreate(method.getDeclaringArkClass().getSignature(), method.getDeclaringArkClass().getGenericsTypeIDs());
    }
    if (node) {
        return tsNode2Type(node, sourceFile, method);
    }
    return UnknownType.getInstanceID();
}

export function tsNode2Type(
    typeNode: ts.TypeNode | ts.TypeParameterDeclaration,
    sourceFile: ts.SourceFile,
    arkInstance: ArkMethod | ArkClass | ArkField,
    genericIndex?: number
): number {
    if (ts.isTypeReferenceNode(typeNode)) {
        return buildTypeFromTypeReference(typeNode, sourceFile, arkInstance);
    } else if (ts.isUnionTypeNode(typeNode) || ts.isIntersectionTypeNode(typeNode)) {
        return buildTypeFromUnionOrIntersection(typeNode, sourceFile, arkInstance);
    } else if (ts.isLiteralTypeNode(typeNode)) {
        return ArkValueTransformer.resolveLiteralTypeNode(typeNode, sourceFile);
    } else if (ts.isTypeLiteralNode(typeNode)) {
        return buildTypeFromTypeLiteral(typeNode, sourceFile, arkInstance);
    } else if (ts.isFunctionTypeNode(typeNode)) {
        return buildTypeFromFunctionType(typeNode, sourceFile, arkInstance);
    } else if (ts.isTypeParameterDeclaration(typeNode)) {
        return buildTypeFromTypeParameter(typeNode, sourceFile, arkInstance, genericIndex);
    } else if (ts.isTupleTypeNode(typeNode)) {
        const typeIDs: number[] = [];
        typeNode.elements.forEach(element => typeIDs.push(tsNode2Type(element, sourceFile, arkInstance)));
        return TupleType.getOrCreate(typeIDs);
    } else if (ts.isArrayTypeNode(typeNode)) {
        return ArrayType.getOrCreate(tsNode2Type((typeNode as ts.ArrayTypeNode).elementType, sourceFile, arkInstance), 1);
    } else if (ts.isParenthesizedTypeNode(typeNode)) {
        return tsNode2Type(typeNode.type, sourceFile, arkInstance);
    } else if (ts.isTypeOperatorNode(typeNode)) {
        return buildTypeFromTypeOperator(typeNode as ts.TypeOperatorNode, sourceFile, arkInstance);
    } else if (ts.isTypeQueryNode(typeNode)) {
        return buildTypeFromTypeQuery(typeNode as ts.TypeQueryNode, sourceFile, arkInstance);
    } else if (typeNode.kind === ts.SyntaxKind.ObjectKeyword) {
        // TODO: type object which is different from Object is needed to support, such as let a: object = {}
        return UnclearReferenceType.getOrCreate('object');
    } else {
        return buildTypeFromPreStr(ts.SyntaxKind[typeNode.kind]);
    }
}

function lookupGenericTypeByName(name: string, arkInstance: ArkMethod | ArkClass | ArkField): number | undefined {
    if (arkInstance instanceof ArkMethod) {
        const found = arkInstance.getGenericTypeIDWithName(name);
        if (found) {
            return found;
        }
        const targetGenericTypeID = arkInstance.getDeclaringArkClass().getGenericTypeIDWithName(name);
        if (targetGenericTypeID) {
            return targetGenericTypeID;
        }
    } else if (arkInstance instanceof ArkClass) {
        const targetGenericTypeID = arkInstance.getGenericTypeIDWithName(name);
        if (targetGenericTypeID) {
            return targetGenericTypeID;
        }
    } else if (arkInstance instanceof ArkField) {
        const targetGenericTypeID = arkInstance.getDeclaringArkClass().getGenericTypeIDWithName(name);
        if (targetGenericTypeID) {
            return targetGenericTypeID;
        }
    }
    return undefined;
}

function buildTypeFromTypeReference(typeNode: ts.TypeReferenceNode, sourceFile: ts.SourceFile, arkInstance: ArkMethod | ArkClass | ArkField): number {
    let realGenericTypeIDs: number[] | undefined;
    if (typeNode.typeArguments) {
        const typeArguments = typeNode.typeArguments;
        const count = typeArguments.length;
        realGenericTypeIDs = new Array<number>(count);
        for (let i = 0; i < count; i++) {
            realGenericTypeIDs[i] = tsNode2Type(typeArguments[i], sourceFile, arkInstance);
        }
    }
    let referenceNodeName = typeNode.typeName;
    if (ts.isQualifiedName(referenceNodeName)) {
        let parameterTypeStr = handleQualifiedName(referenceNodeName as ts.QualifiedName);
        return UnclearReferenceType.getOrCreate(parameterTypeStr, realGenericTypeIDs);
    } else {
        let parameterTypeStr = cloneText(referenceNodeName.text);
        if (parameterTypeStr === Builtin.OBJECT) {
            return Builtin.OBJECT_CLASS_TYPE_ID;
        }
        let genericID = lookupGenericTypeByName(parameterTypeStr, arkInstance);
        if (genericID !== undefined) {
            return genericID;
        }
        return UnclearReferenceType.getOrCreate(parameterTypeStr, realGenericTypeIDs);
    }
}

function buildTypeFromUnionOrIntersection(
    typeNode: ts.UnionTypeNode | ts.IntersectionTypeNode,
    sourceFile: ts.SourceFile,
    arkInstance: ArkMethod | ArkClass | ArkField
): number {
    let multipleTypeParaIDs: number[] = [];
    typeNode.types.forEach(tmpType => {
        multipleTypeParaIDs.push(tsNode2Type(tmpType, sourceFile, arkInstance));
    });
    if (ts.isUnionTypeNode(typeNode)) {
        return UnionType.getOrCreate(multipleTypeParaIDs);
    } else {
        return IntersectionType.getOrCreate(multipleTypeParaIDs);
    }
}

function buildTypeFromTypeLiteral(typeNode: ts.TypeLiteralNode, sourceFile: ts.SourceFile, arkInstance: ArkMethod | ArkClass | ArkField): number {
    let declaringClass: ArkClass;

    if (arkInstance instanceof ArkMethod) {
        declaringClass = arkInstance.getDeclaringArkClass();
    } else if (arkInstance instanceof ArkField) {
        declaringClass = arkInstance.getDeclaringArkClass();
    } else {
        declaringClass = arkInstance;
    }
    let cls: ArkClass = new ArkClass(declaringClass.getDeclaringFileID(), declaringClass.getDeclaringArkNamespace()?.getNamespaceSigID());
    buildNormalArkClassFromArkMethod(typeNode, cls, sourceFile);

    return ClassType.getOrCreate(cls.getSignature());
}

function buildTypeFromFunctionType(typeNode: ts.FunctionTypeNode, sourceFile: ts.SourceFile, arkInstance: ArkMethod | ArkClass | ArkField): number {
    let cls: ArkClass;
    if (arkInstance instanceof ArkMethod) {
        cls = arkInstance.getDeclaringArkClass();
    } else if (arkInstance instanceof ArkClass) {
        cls = arkInstance;
    } else {
        cls = arkInstance.getDeclaringArkClass();
    }
    let mtd: ArkMethod = new ArkMethod(cls.getClassSigID());
    buildArkMethodFromArkClass(typeNode, cls, mtd, sourceFile);
    return mtd.getSignature().getFunctionTypeID();
}

function buildTypeFromTypeParameter(
    typeNode: ts.TypeParameterDeclaration,
    sourceFile: ts.SourceFile,
    arkInstance: ArkMethod | ArkClass | ArkField,
    index?: number
): number {
    const name = cloneText(typeNode.name.text);
    let defaultTypeID;
    if (typeNode.default) {
        defaultTypeID = tsNode2Type(typeNode.default, sourceFile, arkInstance);
    }
    let constraintID;
    if (typeNode.constraint) {
        constraintID = tsNode2Type(typeNode.constraint, sourceFile, arkInstance);
    }
    return GenericType.getOrCreate(name, defaultTypeID, constraintID, index ?? 0);
}

export function buildTypeFromPreStr(preStr: string): number {
    let postStr = '';
    switch (preStr) {
        case 'BooleanKeyword':
            postStr = BOOLEAN_KEYWORD;
            break;
        case 'FalseKeyword':
            postStr = BOOLEAN_KEYWORD;
            break;
        case 'TrueKeyword':
            postStr = BOOLEAN_KEYWORD;
            break;
        case 'NumberKeyword':
            postStr = NUMBER_KEYWORD;
            break;
        case 'NumericLiteral':
            postStr = NUMBER_KEYWORD;
            break;
        case 'FirstLiteralToken':
            postStr = NUMBER_KEYWORD;
            break;
        case 'StringKeyword':
            postStr = STRING_KEYWORD;
            break;
        case 'StringLiteral':
            postStr = STRING_KEYWORD;
            break;
        case 'UndefinedKeyword':
            postStr = UNDEFINED_KEYWORD;
            break;
        case 'NullKeyword':
            postStr = NULL_KEYWORD;
            break;
        case 'AnyKeyword':
            postStr = ANY_KEYWORD;
            break;
        case 'VoidKeyword':
            postStr = VOID_KEYWORD;
            break;
        case 'NeverKeyword':
            postStr = NEVER_KEYWORD;
            break;
        case 'BigIntKeyword':
            postStr = BIGINT_KEYWORD;
            break;
        default:
            postStr = preStr;
    }
    return TypeInference.buildTypeIDFromStr(postStr);
}

function buildTypeFromTypeOperator(typeOperatorNode: ts.TypeOperatorNode, sourceFile: ts.SourceFile, arkInstance: ArkMethod | ArkClass | ArkField): number {
    const typeNode = typeOperatorNode.type;
    const typeID = tsNode2Type(typeNode, sourceFile, arkInstance);

    switch (typeOperatorNode.operator) {
        case ts.SyntaxKind.ReadonlyKeyword: {
            const type = resolveChild(typeID);
            if (type instanceof ArrayType) {
                return ArrayType.getOrCreate(type.getBaseTypeID(), type.getDimension(), true);
            }
            if (type instanceof TupleType) {
                return TupleType.getOrCreate(type.getTypeIDs(), true);
            }
            return typeID;
        }
        case ts.SyntaxKind.KeyOfKeyword:
            return KeyofTypeExpr.getOrCreate(typeID);
        case ts.SyntaxKind.UniqueKeyword:
            return UnknownType.getInstanceID();
        default:
            return UnknownType.getInstanceID();
    }
}

function buildTypeFromTypeQuery(typeQueryNode: ts.TypeQueryNode, sourceFile: ts.SourceFile, arkInstance: ArkMethod | ArkClass | ArkField): number {
    const exprNameNode = typeQueryNode.exprName;
    let opValue: Value;
    if (ts.isQualifiedName(exprNameNode)) {
        if (cloneText(exprNameNode.left.getText(sourceFile)) === THIS_NAME) {
            const fieldName = cloneText(exprNameNode.right.getText(sourceFile));
            let baseLocal: Local;
            let fieldSignature: FieldSignature;
            if (arkInstance instanceof ArkMethod) {
                const declaringClass = arkInstance.getDeclaringArkClass();
                fieldSignature = declaringClass.getFieldWithName(fieldName)?.getSignature() ?? ArkSignatureBuilder.buildFieldSignatureFromFieldName(fieldName);
                baseLocal =
                    arkInstance.getBody()?.getLocalsStorage().get(THIS_NAME) ??
                    new Local(THIS_NAME, ClassType.getOrCreate(declaringClass.getSignature(), declaringClass.getGenericsTypeIDs()));
            } else if (arkInstance instanceof ArkClass) {
                fieldSignature = arkInstance.getFieldWithName(fieldName)?.getSignature() ?? ArkSignatureBuilder.buildFieldSignatureFromFieldName(fieldName);
                baseLocal = new Local(THIS_NAME, ClassType.getOrCreate(arkInstance.getSignature(), arkInstance.getGenericsTypeIDs()));
            } else {
                fieldSignature = arkInstance.getSignature();
                const declaringClass = arkInstance.getDeclaringArkClass();
                baseLocal = new Local(THIS_NAME, ClassType.getOrCreate(declaringClass.getSignature(), declaringClass.getGenericsTypeIDs()));
            }
            opValue = new ArkInstanceFieldRef(baseLocal, fieldSignature);
        } else {
            const exprName = cloneText(exprNameNode.getText(sourceFile));
            opValue = new Local(exprName, UnknownType.getInstanceID());
        }
    } else {
        const exprName = cloneText(exprNameNode.escapedText.toString());
        opValue = new Local(exprName, UnknownType.getInstanceID());
    }

    const declaringKey = arkInstance.getSignature().getHashCode();
    const genericTypeIDs: number[] = [];
    if (typeQueryNode.typeArguments) {
        for (const typeArgument of typeQueryNode.typeArguments) {
            genericTypeIDs.push(tsNode2Type(typeArgument, sourceFile, arkInstance));
        }
    }
    return TypeQueryExpr.getOrCreate(opValue, declaringKey, genericTypeIDs);
}

/**
 * 构建期同名载体统一：声明类型为 UnclearReferenceType（未解析标注，类别未知）且初始化器类型为
 * 同名 ClassType（如 `new SharedArr()` 的 stub——new 语义保证类别是类）时，声明侧统一到初始化器
 * 的 ClassType 实例。仅限纯名字标注（无泛型实参）——带实参的标注（如 `Set<string>`）有完整的
 * 推断期名字解析路径（实参树全链解析），构建期统一反而引入实参形态中间态。统一后与 new 表达式/
 * 构造器 invoke 共享同一 stub 的 temp class 行，目标类后续注册时可一次毕业全链收敛。ArrayType
 * 按 dimension 一致做元素级递归；其余组合一律声明优先（零行为变化）。统一产物仍是 unclear
 * （stub declaring 为 %unk），不影响后续推断路径。
 */
export function unifyDeclaredTypeWithInitializer(declared: Type, initializer: Type): number {
    if (declared instanceof ArrayType && initializer instanceof ArrayType && declared.getDimension() === initializer.getDimension()) {
        const unifiedID = unifyDeclaredTypeWithInitializer(declared.getBaseType(), initializer.getBaseType());
        return unifiedID !== declared.getBaseTypeID() ? ArrayType.getOrCreate(unifiedID, declared.getDimension()) : internChild(declared);
    }
    if (
        initializer instanceof ClassType &&
        declared instanceof UnclearReferenceType &&
        (declared.getRealGenericTypeIDs()?.length ?? 0) === 0 &&
        initializer.getClassSignature().getClassName() === declared.getName()
    ) {
        return internChild(initializer);
    }
    return internChild(declared);
}
