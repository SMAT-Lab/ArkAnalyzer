function callUnknown(target: any): void {
    target.mystery();
}

function main(): void {
    callUnknown(undefined);
}
