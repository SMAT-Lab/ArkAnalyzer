function invoke(cb: () => void): void {
    cb();
}

function first(): void {
}

function second(): void {
}

function main(): void {
    invoke(first);
    invoke(second);
}
