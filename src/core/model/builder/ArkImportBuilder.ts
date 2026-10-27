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

import ts from 'ohos-typescript';
import { FullPosition } from '../../base/Position';
import { ImportInfo, ImportType } from '../ArkImport';
import { IRUtils } from '../../common/IRUtils';
import { ArkFile } from '../ArkFile';
import { ModifierType } from '../ArkBaseModel';
import { cloneText } from '../../common/StringUtils';
import { TEMP_IMPORT_EMPTY_PREFIX } from '../../common/TSConst';

let tempIndex: number = 0;

function importEmpty(): string {
    return `${TEMP_IMPORT_EMPTY_PREFIX}${tempIndex++}`;
}

export function buildImportInfo(node: ts.ImportEqualsDeclaration | ts.ImportDeclaration, sourceFile: ts.SourceFile, arkFile: ArkFile): ImportInfo[] {
    if (ts.isImportDeclaration(node)) {
        return buildImportDeclarationNode(node, sourceFile, arkFile);
    } else if (ts.isImportEqualsDeclaration(node)) {
        return buildImportEqualsDeclarationNode(node, sourceFile, arkFile);
    }
    return [];
}

function buildImportDeclarationNode(node: ts.ImportDeclaration, sourceFile: ts.SourceFile, arkFile: ArkFile): ImportInfo[] {
    const originFullPosition = FullPosition.buildFromNode(node, sourceFile);

    let importInfos: ImportInfo[] = [];
    let importFrom: string = '';
    if (ts.isStringLiteral(node.moduleSpecifier)) {
        importFrom = cloneText(node.moduleSpecifier.text);
    }
    let modifiers = 0;
    // just like: import '../xxx'
    if (!node.importClause) {
        let importClauseName = importEmpty();
        let importInfo = new ImportInfo();
        importInfo.build(importClauseName, ImportType.NONE_IMPORT, importFrom, originFullPosition, modifiers);
        IRUtils.setComments(importInfo, node, sourceFile, arkFile.getScene().getOptions());
        importInfos.push(importInfo);
        return importInfos;
    }
    if (node.importClause.isTypeOnly) {
        modifiers |= ModifierType.TYPE;
    }
    if (node.importClause.isLazy) {
        modifiers |= ModifierType.LAZY;
    }
    //just like: import zs from 'xxx'
    if (node.importClause.name && ts.isIdentifier(node.importClause.name)) {
        let importClauseName = cloneText(node.importClause.name.text);
        const itemPos = FullPosition.buildFromNode(node.importClause.name, sourceFile);
        let importInfo = new ImportInfo();
        importInfo.build(importClauseName, ImportType.IDENTIFIER_IMPORT, importFrom, originFullPosition, modifiers, undefined, itemPos);
        IRUtils.setComments(importInfo, node, sourceFile, arkFile.getScene().getOptions());
        importInfos.push(importInfo);
    }

    if (node.importClause.namedBindings === undefined) {
        return importInfos;
    }

    // just like: import {xxx} from './yyy'
    if (ts.isNamedImports(node.importClause.namedBindings)) {
        const elements = node.importClause.namedBindings.elements;
        if (elements === undefined || elements.length === 0) {
            let importClauseName = importEmpty();
            let importInfo = new ImportInfo();
            importInfo.build(importClauseName, ImportType.NONE_IMPORT, importFrom, originFullPosition, modifiers);
            IRUtils.setComments(importInfo, node, sourceFile, arkFile.getScene().getOptions());
            importInfos.push(importInfo);
            return importInfos;
        }
        elements.forEach(element => {
            if (element.name === undefined || !ts.isIdentifier(element.name)) {
                return;
            }
            let modifier = modifiers;
            if (element.isTypeOnly) {
                modifier |= ModifierType.TYPE;
            }
            let importClauseName = cloneText(element.name.text);
            const itemPos = FullPosition.buildFromNode(element, sourceFile);
            let importInfo = new ImportInfo();
            if (element.propertyName && ts.isIdentifier(element.propertyName)) {
                importInfo.build(
                    importClauseName, ImportType.NAMED_IMPORTS_IMPORT, importFrom,
                    originFullPosition, modifier, cloneText(element.propertyName.text), itemPos
                );
            } else {
                importInfo.build(
                    importClauseName, ImportType.NAMED_IMPORTS_IMPORT, importFrom,
                    originFullPosition, modifier, undefined, itemPos
                );
            }
            IRUtils.setComments(importInfo, node, sourceFile, arkFile.getScene().getOptions());
            importInfos.push(importInfo);
        });
    }

    // just like: import * as ts from 'ohos-typescript'
    if (ts.isNamespaceImport(node.importClause.namedBindings)) {
        if (node.importClause.namedBindings.name && ts.isIdentifier(node.importClause.namedBindings.name)) {
            let importClauseName = cloneText(node.importClause.namedBindings.name.text);
            let importInfo = new ImportInfo();
            let nameBeforeAs = '*';
            const itemPos = FullPosition.buildFromNode(node.importClause.namedBindings.name, sourceFile);
            importInfo.build(importClauseName, ImportType.NAMESPACE_IMPORT, importFrom, originFullPosition, modifiers, nameBeforeAs, itemPos);
            IRUtils.setComments(importInfo, node, sourceFile, arkFile.getScene().getOptions());
            importInfos.push(importInfo);
        }
    }

    return importInfos;
}

function buildImportEqualsDeclarationNode(node: ts.ImportEqualsDeclaration, sourceFile: ts.SourceFile, arkFile: ArkFile): ImportInfo[] {
    const originFullPosition = FullPosition.buildFromNode(node, sourceFile);

    let importInfos: ImportInfo[] = [];
    let modifiers = 0;
    if (node.isTypeOnly) {
        modifiers |= ModifierType.TYPE;
    }
    if (
        node.moduleReference &&
        ts.isExternalModuleReference(node.moduleReference) &&
        node.moduleReference.expression &&
        ts.isStringLiteral(node.moduleReference.expression)
    ) {
        let importFrom = cloneText(node.moduleReference.expression.text);
        let importClauseName = cloneText(node.name.text);
        let importInfo = new ImportInfo();
        importInfo.build(importClauseName, ImportType.EQUALS_IMPORT, importFrom, originFullPosition, modifiers);
        IRUtils.setComments(importInfo, node, sourceFile, arkFile.getScene().getOptions());
        importInfos.push(importInfo);
    }
    return importInfos;
}