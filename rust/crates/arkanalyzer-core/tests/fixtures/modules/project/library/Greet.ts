export function greet(name: string): string {
    return `hello ${name}`;
}

export class Greeter {
    prefix: string = 'hi';

    apply(name: string): string {
        return `${this.prefix} ${name}`;
    }
}
