interface Callback<T> {
    (value: T): void;
}

function notify(cb: Callback<string>): void {
    cb('ready');
}

function onReady(value: string): void {
}

function main(): void {
    notify(onReady);
}
