function usePromise(): void {
    const promise = Promise.resolve(1);
    promise.then((): void => {
    });
}

function main(): void {
    usePromise();
}
