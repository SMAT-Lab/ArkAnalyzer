class Foo {
    x: number = 1;
}

class Box {
    arr: Foo[][] = [[new Foo()]];
}

function main(): Foo {
    let box = new Box();
    let a: Foo = box.arr[0][0];
    return a;
}

main();
