@Entry
@Component
struct Page {
    @State count: number = 0;

    build() {
        Column() {
            Text(`${this.count}`)
            ForEach(this.items, (item: number) => {
                Row()
            }, (item: number) => item.toString())
        }
    }
}

@Component
struct Card {
    @BuilderParam contentBuilder: () => void;

    @Builder
    header() {
        Text('title')
    }

    build() {
        Column() {
            this.header()
            this.contentBuilder()
        }
    }
}

@Entry
@Component
struct PageTwo {
    @Builder
    footer() {
        Row()
    }

    build() {
        Column() {
            Card({ contentBuilder: this.footer })
        }
    }
}
