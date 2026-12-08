@Entry
@Component
export default class Bar {
  @Link x: number;
  @Prop('x') title: string;
  @Link(() => y) z: number;
  @Watch('onChanged') w: string;
  protected readonly y: string = 'a';
  private static bar(): void {}
  public async baz(): Promise<void> {}
  static method(): void {}
}
class Gen<T extends object, in U, out V> { m<K>(a: K): void {} }
@obj.dec
class Skip {}
export declare function fn(): void;
abstract class Abs { abstract m(): void; }
