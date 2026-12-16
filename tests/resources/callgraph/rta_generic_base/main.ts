class Container<T> {
    put(item: T): void {
    }
}

class NumberBox extends Container<number> {
    put(item: number): void {
    }
}

function fill(container: Container<number>): void {
    container.put(1);
}

function main(): void {
    fill(new NumberBox());
}
