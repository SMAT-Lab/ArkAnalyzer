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

export interface Handle {
    readonly kind: number;
    readonly id: number;
}

export interface HandleOwner {
    readonly handle: Handle;
}

export class HandleStore<W extends HandleOwner> {
    private readonly wrappers: Map<string, W> = new Map();

    private static key(handle: Handle): string {
        return `${handle.kind}:${handle.id}`;
    }

    public wrap(handle: Handle, factory: (handle: Handle) => W): W {
        const key = HandleStore.key(handle);
        const existing = this.wrappers.get(key);
        if (existing !== undefined) {
            return existing;
        }
        const created = factory(handle);
        this.wrappers.set(key, created);
        return created;
    }

    public get(handle: Handle): W | undefined {
        return this.wrappers.get(HandleStore.key(handle));
    }

    public get size(): number {
        return this.wrappers.size;
    }

    public clear(): void {
        this.wrappers.clear();
    }
}
