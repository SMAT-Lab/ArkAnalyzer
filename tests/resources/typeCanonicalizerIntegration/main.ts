class Container<T> {
    value: T;

    constructor(v: T) {
        this.value = v;
    }
}

function useArrayA(): void {
    let a: number[] = [1, 2, 3];
    console.log(a.length);
}

function useArrayB(): void {
    let b: number[] = [4, 5, 6];
    console.log(b.length);
}

function useGenericA(): Container<number> {
    let ca: Container<number> = new Container<number>(1);
    return ca;
}

function useGenericB(): Container<number> {
    let cb: Container<number> = new Container<number>(2);
    return cb;
}

function useGenericC(): Container<string> {
    let cc: Container<string> = new Container<string>('x');
    return cc;
}
