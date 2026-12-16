class Foo {
    x: number = 1;
}

function main(): Foo {
    let inner: Foo[] = [new Foo()];
    let outer: Foo[][] = [inner];
    let a: Foo = outer[0][0];
    return a;
}

main();
