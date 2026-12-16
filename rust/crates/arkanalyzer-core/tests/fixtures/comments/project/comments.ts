/** Calculator accumulates values. */
export class Calculator {
    /** The running total. */
    total: number = 0;

    /**
     * Adds a value to the total.
     * @param {number} value - the value to add
     * @returns {number} the new total
     */
    add(value: number): number {
        this.total = this.total + value;
        return this.total;
    }

    /** Resets the total. */
    reset(): void {
        this.total = 0;
    }
}
