export class Loader {
    public async load(): Promise<void> {
        let a = await import('./mod');
        const z = a.ZipCodeValidator;
        const f = a.testing;
        z;
        f;
    }
}
