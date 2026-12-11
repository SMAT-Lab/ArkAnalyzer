export class Account {
    id: string;

    constructor(id: string) {
        this.id = id;
    }
}

export class Animal {
    move(distance: number): void {
        distance;
    }
}

export class Snake extends Animal {
    move(distance: number): void {
        super.move(distance);
    }
}

export class User extends Account {
    constructor(id: string) {
        super(id);
    }

    get accountID(): string {
        return this.id;
    }
}
