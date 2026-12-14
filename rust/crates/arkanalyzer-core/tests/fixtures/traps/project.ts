function risky(): void {
    try {
        console.log('a');
    } catch (e) {
        console.log(e);
    } finally {
        console.log('done');
    }
}

function nested(): void {
    try {
        try {
            console.log('inner');
        } catch (inner) {
            console.log(inner);
        }
    } catch (outer) {
        console.log(outer);
    }
}

function onlyFinally(): void {
    try {
        console.log('x');
    } finally {
        console.log('y');
    }
}
