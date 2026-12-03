@Component
export struct Foo {
  @State count: number = 0;
  @Prop title: string;
  private static bar(): void {}
  public async baz(): Promise<void> {}
}
@Entry
@Component
export default class Bar {
  @Link x: number;
  protected readonly y: string = 'a';
  static method(): void {}
}
export declare function fn(): void;
abstract class Abs { abstract m(): void; }
interface I { @dec prop: number; }
