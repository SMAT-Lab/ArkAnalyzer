namespace A {
    export class Base {
        greet(): void {
        }
    }

    export class Impl extends Base {
        greet(): void {
        }
    }
}

namespace B {
    export class Base {
        greet(): void {
        }
    }

    export class Impl extends Base {
        greet(): void {
        }
    }
}

function useA(base: A.Base): void {
    base.greet();
}

function useB(base: B.Base): void {
    base.greet();
}

function main(): void {
    useA(new A.Impl());
    useB(new B.Impl());
}
