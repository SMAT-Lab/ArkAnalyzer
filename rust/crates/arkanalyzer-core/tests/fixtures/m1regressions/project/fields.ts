export class Counter {
    static #userCount = 0;

    static {
        this.#userCount = -1;
    }
}

export const objectWithAccessor = {
    _value: 0,
    get accessor(): string {
        return 'getter';
    },
    set accessor(value: string) {
        value;
    },
};

export const readAccessor = objectWithAccessor.accessor;
