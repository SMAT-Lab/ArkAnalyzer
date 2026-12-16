function onReady(): void {
}

class Holder {
    cb: () => void = onReady;

    invoke(): void {
        this.cb();
    }
}

function runHolder(): void {
    const holder = new Holder();
    holder.invoke();
}

function main(): void {
    runHolder();
}
