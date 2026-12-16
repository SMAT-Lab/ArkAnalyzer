class Base {
    greet(): void {
    }
}

class Ghost extends Base {
    greet(): void {
    }
}

function unreachable(): void {
    const ghost = new Ghost();
    ghost.greet();
}

function useBase(): void {
    const base = new Base();
    base.greet();
}

function main(): void {
    useBase();
}
