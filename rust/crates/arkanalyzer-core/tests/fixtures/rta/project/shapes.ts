export class Shape {
    name(): string {
        return 'shape';
    }
}

export class Circle extends Shape {
    name(): string {
        return 'circle';
    }
}

export function describe(shape: Shape): string {
    return shape.name();
}

export function run(): string {
    const circle = new Circle();
    return describe(circle);
}
