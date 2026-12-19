// Copyright (c) 2026 Huawei Device Co., Ltd.
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;

pub(super) fn parallel_map_indexed<T, F>(len: usize, threads: usize, work: F) -> Vec<T>
where
    T: Send,
    F: Fn(usize) -> T + Sync,
{
    let threads = threads.min(len);
    if threads <= 1 {
        return (0..len).map(work).collect();
    }
    let next = AtomicUsize::new(0);
    let collected: Vec<Vec<(usize, T)>> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|_| {
                let next = &next;
                let work = &work;
                scope.spawn(move || {
                    let mut results = Vec::new();
                    collect_indexed_work(next, len, work, &mut results);
                    results
                })
            })
            .collect();
        handles.into_iter().map(|handle| handle.join().expect("parallel work panicked")).collect()
    });
    let mut slots: Vec<Option<T>> = (0..len).map(|_| None).collect();
    for part in collected {
        for (index, value) in part {
            slots[index] = Some(value);
        }
    }
    slots.into_iter().map(|slot| slot.expect("parallel work filled every index")).collect()
}

fn collect_indexed_work<T, F>(next: &AtomicUsize, len: usize, work: &F, results: &mut Vec<(usize, T)>)
where
    F: Fn(usize) -> T,
{
    loop {
        let index = next.fetch_add(1, Ordering::Relaxed);
        if index >= len {
            break;
        }
        results.push((index, work(index)));
    }
}
