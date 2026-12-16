function runLater(cb: () => void): void {
    const wrapper = (): void => {
        cb();
    };
    wrapper();
}

function job(): void {
}

function main(): void {
    runLater(job);
}
