class Foo {
    x: number = 1;
}

function make(): Foo {
    return new Foo();
}

function entry(): Foo {
    let a: Foo = new Foo();
    let b: Foo = a;
    return b;
}

function main(): Foo {
    let a: Foo = make();
    let b: Foo = a;
    return b;
}

entry();
main();
