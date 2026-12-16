function handler(): void {
}

function useArray(): void {
    const handlers: (() => void)[] = [];
    handlers.push(handler);
}

function main(): void {
    useArray();
}
