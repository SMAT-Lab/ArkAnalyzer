export namespace Caser {
    const localRegex: RegExp = new RegExp('a', 'i');

    export function run(text: string): Array<string> {
        return localRegex.exec(text) ? [text] : [];
    }
}
