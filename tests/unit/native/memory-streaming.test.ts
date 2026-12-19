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

import * as path from 'path';
import { describe, expect, it } from 'vitest';
import { createNativeScene, loadNativeAddon, NativeLoadError } from '../../../src/native';

const modulesProject = path.resolve(__dirname, '..', '..', '..', 'rust', 'crates', 'arkanalyzer-core', 'tests', 'fixtures', 'modules', 'project');
const projectDir = path.resolve(__dirname, '..', '..', 'resources', 'defUseChain');

function nativeAvailable(): boolean {
    try {
        loadNativeAddon();
        return true;
    } catch (error) {
        if (error instanceof NativeLoadError) {
            return false;
        }
        throw error;
    }
}

function counts(usage: { values: number; stmts: number; cfgs: number; models: number; strings: number }) {
    return { values: usage.values, stmts: usage.stmts, cfgs: usage.cfgs, models: usage.models, strings: usage.strings };
}

describe('native facade: memory usage, streaming reports and release', () => {
    const available = nativeAvailable();

    it.skipIf(!available)('reports live memory usage with RSS and arena/model counts', () => {
        const facade = createNativeScene();
        facade.build(projectDir);
        facade.inferTypes(1);

        const usage = facade.memoryUsage();
        expect(usage.rssBytes).toBeGreaterThan(0);
        expect(usage.rssMb).toBeGreaterThan(0);
        expect(usage.rssMb).toBeCloseTo(usage.rssBytes / 1048576, 6);
        expect(usage.values).toBeGreaterThan(0);
        expect(usage.stmts).toBeGreaterThan(0);
        expect(usage.cfgs).toBeGreaterThan(0);
        expect(usage.models).toBeGreaterThan(0);
        expect(usage.strings).toBeGreaterThan(0);

        const again = facade.memoryUsage();
        expect(counts(again)).toEqual(counts(usage));
    });

    it.skipIf(!available)('reports a within-budget streaming build whose live counts match a full build', () => {
        const facade = createNativeScene();
        const report = facade.buildStreaming(modulesProject, undefined, { memoryBudgetBytes: 2 ** 40 });

        expect(report.modules).toBe(2);
        expect(report.skippedModules).toBe(0);
        expect(report.filesBuilt).toBe(2);
        expect(report.filesDisposed).toBe(0);
        expect(report.irReleased).toBe(0);
        expect(report.budgetBytes).toBe(2 ** 40);
        expect(report.budgetOutcome).toBe('Within');
        expect(report.evicted).toBe(0);
        expect(report.baselineRssBytes).toBeGreaterThan(0);
        expect(report.peakRssBytes).toBeGreaterThanOrEqual(report.baselineRssBytes);
        expect(report.peakRssBytes).toBeGreaterThanOrEqual(report.live.rssBytes);
        expect(report.elapsedMs).toBeGreaterThan(0);

        expect(report.perModule.map(module => [module.moduleId, module.moduleName, module.filesBuilt])).toEqual([
            [1, 'library', 1],
            [0, 'entry', 1],
        ]);
        for (const module of report.perModule) {
            expect(module.budgetOutcome).toBe('Within');
            expect(module.evicted).toBe(false);
            expect(module.filesDisposed).toBe(0);
            expect(module.irReleased).toBe(0);
            expect(module.elapsedMs).toBeGreaterThan(0);
            expect(module.peakRssBytes).toBeGreaterThanOrEqual(module.rssBytes);
            expect(module.values).toBeGreaterThan(0);
            expect(module.stmts).toBeGreaterThan(0);
            expect(module.cfgs).toBeGreaterThan(0);
            expect(module.models).toBeGreaterThan(0);
        }
        expect(report.live.rssBytes).toBeGreaterThan(0);
        expect(report.live.rssMb).toBeCloseTo(report.live.rssBytes / 1048576, 6);
        expect(counts(report.live)).toEqual(counts(facade.memoryUsage()));

        const full = createNativeScene();
        full.build(modulesProject);
        expect(counts(report.live)).toEqual(counts(full.memoryUsage()));
    });

    it.skipIf(!available)('defaults to no budget and reports Within when options are omitted', () => {
        const facade = createNativeScene();
        const report = facade.buildStreaming(modulesProject);

        expect(report.budgetBytes).toBeUndefined();
        expect(report.budgetOutcome).toBe('Within');
        expect(report.evicted).toBe(0);
        expect(report.modules).toBe(2);
        expect(report.skippedModules).toBe(0);
        expect(report.perModule.every(module => module.budgetOutcome === 'Within' && !module.evicted)).toBe(true);
    });

    it.skipIf(!available)('stops with Exceeded and reports the evicted IR when the budget is too tight', () => {
        const facade = createNativeScene();
        const report = facade.buildStreaming(modulesProject, undefined, { memoryBudgetBytes: 1 });

        expect(report.budgetBytes).toBe(1);
        expect(report.budgetOutcome).toBe('Exceeded');
        expect(report.modules).toBe(1);
        expect(report.skippedModules).toBe(1);
        expect(report.filesBuilt).toBe(1);
        expect(report.filesDisposed).toBe(0);
        expect(report.irReleased).toBe(1);
        expect(report.evicted).toBe(1);
        expect(report.perModule).toHaveLength(1);

        const only = report.perModule[0];
        expect(only.moduleId).toBe(1);
        expect(only.moduleName).toBe('library');
        expect(only.filesBuilt).toBe(1);
        expect(only.irReleased).toBe(1);
        expect(only.budgetOutcome).toBe('Exceeded');
        expect(only.evicted).toBe(true);
        expect(only.values).toBeGreaterThan(report.live.values);
        expect(only.stmts).toBeGreaterThan(report.live.stmts);
        expect(facade.projectFiles().map(file => file.name)).toEqual(['library/Greet.ts']);
        expect(counts(report.live)).toEqual(counts(facade.memoryUsage()));
    });

    it.skipIf(!available)('disposes streaming modules one by one and exposes their archived classes', () => {
        const facade = createNativeScene();
        const report = facade.buildStreaming(modulesProject, undefined, { disposeModules: true });

        expect(report.modules).toBe(2);
        expect(report.filesBuilt).toBe(2);
        expect(report.filesDisposed).toBe(2);
        expect(report.irReleased).toBe(0);
        expect(report.budgetOutcome).toBe('Within');
        expect(report.evicted).toBe(2);
        for (const module of report.perModule) {
            expect(module.filesBuilt).toBe(1);
            expect(module.filesDisposed).toBe(1);
            expect(module.evicted).toBe(true);
            expect(module.irReleased).toBe(0);
        }
        expect(facade.projectFiles()).toEqual([]);

        const archived = facade.archivedClasses();
        expect(archived).toHaveLength(4);
        expect(archived.map(cls => cls.name)).toEqual(expect.arrayContaining(['Greeter', 'EntryPage']));
        const greeter = archived.find(cls => cls.name === 'Greeter')!;
        expect(greeter.methodNames).toEqual(expect.arrayContaining(['apply']));
        expect(greeter.fieldNames).toContain('prefix');
        expect(archived.every(cls => cls.id > 0)).toBe(true);

        const live = facade.memoryUsage();
        expect(counts(live)).toEqual(counts(report.live));
        const full = createNativeScene();
        full.build(modulesProject);
        expect(live.values).toBeLessThan(full.memoryUsage().values);
        expect(live.models).toBeLessThan(full.memoryUsage().models);
    });

    it.skipIf(!available)('releases module IR while keeping the models and files addressable', () => {
        const facade = createNativeScene();
        facade.buildByModule(modulesProject);
        const library = facade.modules().find(module => module.moduleName === 'library')!;
        const before = facade.memoryUsage();
        const beforeSnapshot = facade.sceneSnapshot(false);

        const stats = facade.releaseModuleIr(library.id);
        expect(stats.methods).toBeGreaterThan(0);
        expect(stats.cfgs).toBeGreaterThan(0);
        expect(stats.values).toBeGreaterThan(0);
        expect(stats.stmts).toBeGreaterThan(0);

        const after = facade.memoryUsage();
        expect(after.values).toBe(before.values - stats.values);
        expect(after.stmts).toBe(before.stmts - stats.stmts);
        expect(after.cfgs).toBe(before.cfgs - stats.cfgs);
        expect(after.models).toBe(before.models);
        expect(after.strings).toBe(before.strings);
        expect(facade.archivedClasses()).toEqual([]);
        expect(facade.projectFiles().map(file => file.name).sort()).toEqual([...beforeSnapshot.files.name].sort());
        expect(facade.sceneSnapshot(false).counts.classes).toBe(beforeSnapshot.counts.classes);
        expect(facade.classSnapshot('Greeter')).not.toBeNull();

        expect(facade.releaseModuleIr(library.id)).toEqual({ methods: 0, cfgs: 0, values: 0, stmts: 0 });
        expect(facade.releaseModuleIr(999999)).toEqual({ methods: 0, cfgs: 0, values: 0, stmts: 0 });
        expect(counts(facade.memoryUsage())).toEqual(counts(after));
    });

    it.skipIf(!available)('disposes one module, archives its classes and keeps live listings separate', () => {
        const facade = createNativeScene();
        facade.buildByModule(modulesProject);
        const entry = facade.modules().find(module => module.moduleName === 'entry')!;
        const before = facade.memoryUsage();
        const beforeSnapshot = facade.sceneSnapshot(false);
        expect(beforeSnapshot.classes.name).toContain('EntryPage');
        expect(facade.archivedClasses()).toEqual([]);

        expect(facade.disposeModule(entry.id)).toBe(1);
        expect(facade.disposeModule(entry.id)).toBe(0);
        const archived = facade.archivedClasses();
        expect(archived.map(cls => cls.name)).toEqual(expect.arrayContaining(['EntryPage']));
        const liveSnapshot = facade.sceneSnapshot(false);
        expect(liveSnapshot.classes.name).not.toContain('EntryPage');
        expect(facade.projectFiles().map(file => file.name)).toEqual(['library/Greet.ts']);

        const after = facade.memoryUsage();
        expect(after.values).toBeLessThan(before.values);
        expect(after.models).toBeLessThan(before.models);
        expect(after.rssBytes).toBeGreaterThan(0);

        expect(facade.disposeAllModules()).toBe(1);
        expect(facade.projectFiles()).toEqual([]);
        expect(facade.archivedClasses().length).toBeGreaterThanOrEqual(archived.length);
        expect(facade.disposeAllModules()).toBe(0);
    });
});
