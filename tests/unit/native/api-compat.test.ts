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

import { existsSync, readFileSync } from 'fs';
import * as path from 'path';
import { describe, expect, it } from 'vitest';

function collectExports(entry: string, seen: Set<string>, names: Set<string>): void {
    const resolved = path.resolve(entry);
    if (seen.has(resolved) || !existsSync(resolved)) {
        return;
    }
    seen.add(resolved);
    const text = readFileSync(resolved, 'utf-8');
    for (const match of text.matchAll(/export\s+(?:declare\s+)?(?:abstract\s+)?(?:class|interface|type|enum|const|function)\s+([A-Za-z0-9_]+)/g)) {
        names.add(match[1]);
    }
    for (const match of text.matchAll(/export\s*\{\s*([^}]+)\}\s*from\s*'([^']+)'/g)) {
        const target = path.resolve(path.dirname(resolved), `${match[2]}.d.ts`);
        collectExports(target, seen, names);
    }
    for (const match of text.matchAll(/export\s+\*\s+from\s+'([^']+)'/g)) {
        const target = path.resolve(path.dirname(resolved), `${match[1]}.d.ts`);
        collectExports(target, seen, names);
    }
}

const repoRoot = path.resolve(__dirname, '..', '..', '..');
const declarations = path.join(repoRoot, 'lib', 'index.d.ts');
const baselinePath = path.join(repoRoot, 'tests', 'unit', 'native', 'public-api-baseline.json');

describe('public API compatibility', () => {
    it.skipIf(!existsSync(declarations))('keeps the published type surface unchanged', () => {
        const names = new Set<string>();
        collectExports(declarations, new Set(), names);
        const actual = [...names].sort();
        const baseline = JSON.parse(readFileSync(baselinePath, 'utf-8')) as { names: string[] };
        expect(actual).toEqual(baseline.names);
    });

    it('does not export native internals from the package entry', () => {
        const entry = readFileSync(path.join(repoRoot, 'src', 'index.ts'), 'utf-8');
        expect(entry).not.toContain('./native');
        expect(entry).not.toContain('NativeScene');
        expect(entry).not.toContain('ArkNativeError');
    });
});
