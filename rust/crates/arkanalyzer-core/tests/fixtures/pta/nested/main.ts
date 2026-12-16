class Foo {
    x: number = 1;
}

function main(): Foo {
    let nested: Foo[][] = [[new Foo()]];
    let inner: Foo[] = nested[0];
    let a: Foo = inner[0];
    return a;
}

main();
