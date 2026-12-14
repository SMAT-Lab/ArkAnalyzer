export function sumTo(limit: number): number {
    let total = 0;
    let i = 0;
    while (i < limit) {
        total = total + i;
        i = i + 1;
    }
    return total;
}

export function countEven(limit: number): number {
    let count = 0;
    for (let i = 0; i < limit; i = i + 1) {
        if (i % 2 === 0) {
            count = count + 1;
        }
    }
    return count;
}
