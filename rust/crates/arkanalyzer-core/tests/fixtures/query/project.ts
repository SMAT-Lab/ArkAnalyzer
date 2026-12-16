namespace ns {
    export class Foo {
        field: number = 1;

        bar(): number {
            return this.field;
        }

        static create(): Foo {
            return new Foo();
        }
    }
}

class Baz {
    qux(): void {
    }
}

function top(): void {
}
