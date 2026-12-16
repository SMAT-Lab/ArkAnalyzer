function schedule(cb: () => void): void {
    cb();
}

function start(cb: () => void): void {
    schedule(cb);
}

function job(): void {
}

function main(): void {
    start(job);
}
