export class Box {
    value: number = 0;

    read(): number {
        return this.value;
    }
}

export function combine(box: Box): number {
    const first = box.read();
    const second = first + 1;
    box.value = second;
    return box.value;
}

export function cross(box: Box, flag: boolean): number {
    if (flag) {
        box.value = 1;
    }
    return box.read();
}
