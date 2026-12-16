export function classify(value: number): string {
    let label = 'zero';
    if (value > 0) {
        label = 'positive';
    } else {
        label = 'negative';
    }
    return label;
}

export function pick(flag: boolean): number {
    if (flag) {
        return 1;
    }
    return 2;
}
