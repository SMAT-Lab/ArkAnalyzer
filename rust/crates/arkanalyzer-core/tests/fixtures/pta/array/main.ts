class Foo {
    x: number = 1;
}

class Box {
    arr: Foo[] = [];
}

function getFirst(arr: Foo[]): Foo {
    return arr[0];
}

function main(): Foo {
    let box = new Box();
    box.arr = [new Foo()];
    let a: Foo = box.arr[0];
    return a;
}

main();

function nested(): Foo {
    let nestedArr: Foo[][] = [[new Foo()]];
    let a: Foo = nestedArr[0][0];
    return a;
}

nested();
