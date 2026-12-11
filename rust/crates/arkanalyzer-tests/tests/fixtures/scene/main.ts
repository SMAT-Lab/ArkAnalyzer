import { Helper } from './helper';

export interface Shape {
    area(): number;
}

export class Base {
    id: number = 1;
}

export class Derived extends Base implements Shape {
    name: string = 'derived';
    static count: number = 0;

    constructor(name: string) {
        super();
        this.name = name;
    }

    area(): number {
        return this.id;
    }

    greet(): string {
        return this.name;
    }
}

export namespace Ns {
    export const value: number = 2;

    export class Inner {
        flag: boolean = true;
    }
}

function compute(x: number): number {
    let y = x + 1;
    if (y > 0) {
        y = y * 2;
    }
    return y;
}

export function main(): void {
    const helper = new Helper();
    helper.run();
    compute(1);
}
