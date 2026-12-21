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

//! Page-returning allocator for measurement binaries and tests.
//!
//! macOS `libmalloc` keeps freed pages mapped (and `malloc_zone_pressure_relief` is a no-op on
//! this host), so a `resident_size` read after `free` stays at the peak.
//! Small blocks come from per-size-class mmap slabs (16 KiB to 1 MiB, so a slab covers a short
//! allocation window and mostly shares one lifetime); a slab is returned with `munmap` as soon
//! as its last block is freed. Large blocks are their own mapping. RSS after dispose then
//! tracks live objects instead of allocator caches. Only measurement binaries and tests use it;
//! the library never installs a global allocator.

use std::alloc::{GlobalAlloc, Layout};
use std::cell::UnsafeCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicUsize, Ordering};

const SLAB_ALIGN: usize = 1 << 20;
const MIN_SLAB: usize = 16 * 1024;
const MAX_SLAB: usize = 1 << 20;
const HEADER_SIZE: usize = 64;
const MAX_CLASS: usize = 1 << 17;
const CLASSES: usize = 14;
const SLAB_MAGIC: u64 = 0x5236_534c_4142_0001;
const LARGE_MAGIC: u64 = 0x5236_4c41_5247_0002;

const PROT_READ: i32 = 1;
const PROT_WRITE: i32 = 2;
const MAP_PRIVATE: i32 = 0x0002;
#[cfg(target_os = "macos")]
const MAP_ANON: i32 = 0x1000;
#[cfg(target_os = "linux")]
const MAP_ANON: i32 = 0x0020;
const PAGE_SIZE: usize = 16 * 1024;

unsafe extern "C" {
    fn mmap(addr: *mut c_void, len: usize, prot: i32, flags: i32, fd: i32, offset: i64) -> *mut c_void;
    fn munmap(addr: *mut c_void, len: usize) -> i32;
}

#[repr(C)]
struct SlabHeader {
    magic: u64,
    class: u32,
    used: u32,
    cap: u32,
    bump: u32,
    free_head: *mut u8,
    next_slab: *mut SlabHeader,
    prev_slab: *mut SlabHeader,
    total: usize,
}

#[repr(C)]
struct LargeHeader {
    magic: u64,
    raw_base: *mut c_void,
    raw_len: usize,
    requested: usize,
    padding: [u64; 4],
}

#[derive(Clone, Copy)]
struct ClassState {
    head: *mut SlabHeader,
    partial: usize,
}

struct State {
    classes: [ClassState; CLASSES],
}

unsafe impl Send for State {}
unsafe impl Sync for State {}

impl State {
    const fn new() -> Self {
        Self {
            classes: [ClassState {
                head: std::ptr::null_mut(),
                partial: 0,
            }; CLASSES],
        }
    }
}

struct SpinMutex<T> {
    locked: AtomicBool,
    data: UnsafeCell<T>,
}

unsafe impl<T: Send> Sync for SpinMutex<T> {}

impl<T> SpinMutex<T> {
    const fn new(data: T) -> Self {
        Self {
            locked: AtomicBool::new(false),
            data: UnsafeCell::new(data),
        }
    }

    fn lock(&self) -> *mut T {
        while self.locked.compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() {
            while self.locked.load(Ordering::Relaxed) {
                std::hint::spin_loop();
            }
        }
        self.data.get()
    }

    fn unlock(&self) {
        self.locked.store(false, Ordering::Release);
    }
}

static STATE: SpinMutex<State> = SpinMutex::new(State::new());
static MAPPED: AtomicIsize = AtomicIsize::new(0);
static CLASS_SLABS: [AtomicUsize; CLASSES] = [const { AtomicUsize::new(0) }; CLASSES];
static CLASS_BYTES: [AtomicUsize; CLASSES] = [const { AtomicUsize::new(0) }; CLASSES];
static CLASS_CREATED: [AtomicUsize; CLASSES] = [const { AtomicUsize::new(0) }; CLASSES];

pub fn debug_stats() -> String {
    let mut out = String::new();
    for class in 0..CLASSES {
        let slabs = CLASS_SLABS[class].load(Ordering::Relaxed);
        let bytes = CLASS_BYTES[class].load(Ordering::Relaxed);
        let created = CLASS_CREATED[class].load(Ordering::Relaxed);
        if created > 0 || slabs > 0 {
            out.push_str(&format!(
                "class {} stride {} slabs {} created {} bytes {:.1} MB\n",
                class,
                16usize << class,
                slabs,
                created,
                bytes as f64 / 1048576.0
            ));
        }
    }
    out
}

/// Bytes currently mapped by this allocator (live slabs plus large blocks).
pub fn mapped_bytes() -> usize {
    MAPPED.load(Ordering::Relaxed).max(0) as usize
}

fn add_mapped(delta: isize) {
    MAPPED.fetch_add(delta, Ordering::Relaxed);
}

fn class_index(size: usize, align: usize) -> Option<usize> {
    if align > 64 {
        return None;
    }
    let need = size.max(align).max(16);
    if need > MAX_CLASS {
        return None;
    }
    Some((need.next_power_of_two().trailing_zeros() - 4) as usize)
}

fn align_up(value: usize, align: usize) -> usize {
    (value + align - 1) & !(align - 1)
}

fn slab_size_for(class: usize) -> usize {
    let stride = 16usize << class;
    (stride * 32).clamp(MIN_SLAB, MAX_SLAB)
}

unsafe fn create_slab(class: usize) -> *mut SlabHeader {
    let stride = 16usize << class;
    let slab_size = slab_size_for(class);
    let cap = (slab_size - HEADER_SIZE) / stride;
    let map_len = slab_size + SLAB_ALIGN;
    let raw = unsafe { mmap(std::ptr::null_mut(), map_len, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANON, -1, 0) };
    if raw == usize::MAX as *mut c_void || raw.is_null() {
        return std::ptr::null_mut();
    }
    add_mapped(map_len as isize);
    let raw_addr = raw as usize;
    let base = align_up(raw_addr, SLAB_ALIGN);
    let prefix = base - raw_addr;
    let suffix = map_len - prefix - slab_size;
    if prefix > 0 {
        unsafe { munmap(raw, prefix) };
        add_mapped(-(prefix as isize));
    }
    if suffix > 0 {
        unsafe { munmap((base + slab_size) as *mut c_void, suffix) };
        add_mapped(-(suffix as isize));
    }
    CLASS_SLABS[class].fetch_add(1, Ordering::Relaxed);
    CLASS_BYTES[class].fetch_add(slab_size, Ordering::Relaxed);
    CLASS_CREATED[class].fetch_add(1, Ordering::Relaxed);
    let header = base as *mut SlabHeader;
    unsafe {
        std::ptr::write(
            header,
            SlabHeader {
                magic: SLAB_MAGIC,
                class: class as u32 + 1,
                used: 0,
                cap: cap as u32,
                bump: 0,
                free_head: std::ptr::null_mut(),
                next_slab: std::ptr::null_mut(),
                prev_slab: std::ptr::null_mut(),
                total: slab_size,
            },
        );
    }
    header
}

unsafe fn allocate_large(size: usize, align: usize) -> *mut u8 {
    let align_req = align.max(16);
    let payload = align_up(size.max(1), 8);
    let map_len = align_up(payload + HEADER_SIZE + align_req, PAGE_SIZE);
    let raw = unsafe { mmap(std::ptr::null_mut(), map_len, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANON, -1, 0) };
    if raw == usize::MAX as *mut c_void || raw.is_null() {
        return std::ptr::null_mut();
    }
    add_mapped(map_len as isize);
    let ptr = align_up(raw as usize + HEADER_SIZE, align_req);
    let header = (ptr - HEADER_SIZE) as *mut LargeHeader;
    unsafe {
        std::ptr::write(
            header,
            LargeHeader {
                magic: LARGE_MAGIC,
                raw_base: raw,
                raw_len: map_len,
                requested: size,
                padding: [0; 4],
            },
        );
    }
    ptr as *mut u8
}

unsafe fn free_large(header: *mut LargeHeader) {
    let raw_base = unsafe { (*header).raw_base };
    let raw_len = unsafe { (*header).raw_len };
    add_mapped(-(raw_len as isize));
    unsafe {
        munmap(raw_base, raw_len);
    }
}

unsafe fn unlink_slab(state: *mut State, class: usize, slab: *mut SlabHeader) {
    unsafe {
        let previous = (*slab).prev_slab;
        let next = (*slab).next_slab;
        if previous.is_null() {
            (*state).classes[class].head = next;
        } else {
            (*previous).next_slab = next;
        }
        if !next.is_null() {
            (*next).prev_slab = previous;
        }
        (*slab).prev_slab = std::ptr::null_mut();
        (*slab).next_slab = std::ptr::null_mut();
    }
}

unsafe fn insert_front(state: *mut State, class: usize, slab: *mut SlabHeader) {
    unsafe {
        let head = (*state).classes[class].head;
        (*slab).prev_slab = std::ptr::null_mut();
        (*slab).next_slab = head;
        if !head.is_null() {
            (*head).prev_slab = slab;
        }
        (*state).classes[class].head = slab;
    }
}

unsafe fn take_slab_block(stride: usize, slab: *mut SlabHeader) -> *mut u8 {
    let header = unsafe { &mut *slab };
    if !header.free_head.is_null() {
        let block = header.free_head;
        header.free_head = unsafe { *(block as *mut *mut u8) };
        header.used += 1;
        return block;
    }
    if header.bump < header.cap {
        let block = unsafe { (slab as *mut u8).add(HEADER_SIZE + stride * header.bump as usize) };
        header.bump += 1;
        header.used += 1;
        return block;
    }
    std::ptr::null_mut()
}

unsafe fn alloc_from_partial_slab(state: *mut State, class: usize, stride: usize) -> Option<*mut u8> {
    let head = unsafe { (*state).classes[class].head };
    let mut slab = head;
    while !slab.is_null() {
        let block = unsafe { try_alloc_from_slab(state, class, stride, head, slab) };
        if !block.is_null() {
            return Some(block);
        }
        slab = unsafe { (*slab).next_slab };
    }
    unsafe { (*state).classes[class].partial = 0 };
    None
}

unsafe fn try_alloc_from_slab(state: *mut State, class: usize, stride: usize, head: *mut SlabHeader, slab: *mut SlabHeader) -> *mut u8 {
    let block = unsafe { take_slab_block(stride, slab) };
    if block.is_null() {
        return block;
    }
    let header = unsafe { &mut *slab };
    let full = header.free_head.is_null() && header.bump >= header.cap;
    if full {
        unsafe { (*state).classes[class].partial -= 1 };
    } else if slab != head {
        unsafe { unlink_slab(state, class, slab) };
        unsafe { insert_front(state, class, slab) };
    }
    STATE.unlock();
    block
}

pub struct PageAllocator;

unsafe impl GlobalAlloc for PageAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let Some(class) = class_index(layout.size(), layout.align()) else {
            return unsafe { allocate_large(layout.size(), layout.align()) };
        };
        let stride = 16usize << class;
        let state = STATE.lock();
        if unsafe { (*state).classes[class].partial } > 0 {
            if let Some(block) = unsafe { alloc_from_partial_slab(state, class, stride) } {
                return block;
            }
        }
        let fresh = unsafe { create_slab(class) };
        if fresh.is_null() {
            STATE.unlock();
            return std::ptr::null_mut();
        }
        unsafe { insert_front(state, class, fresh) };
        unsafe { (*state).classes[class].partial += 1 };
        let header = unsafe { &mut *fresh };
        header.bump = 1;
        header.used = 1;
        STATE.unlock();
        unsafe { (fresh as *mut u8).add(HEADER_SIZE) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, _layout: Layout) {
        if ptr.is_null() {
            return;
        }
        let before = unsafe { (ptr as *const u64).sub(HEADER_SIZE / 8) };
        if unsafe { std::ptr::read_volatile(before) } == LARGE_MAGIC {
            unsafe { free_large((ptr as usize - HEADER_SIZE) as *mut LargeHeader) };
            return;
        }
        let base = (ptr as usize) & !(SLAB_ALIGN - 1);
        let header = base as *mut SlabHeader;
        unsafe {
            if (*header).magic != SLAB_MAGIC {
                return;
            }
            let class = (*header).class as usize - 1;
            let state = STATE.lock();
            let slab = header;
            let header = &mut *header;
            let was_full = header.free_head.is_null() && header.bump >= header.cap;
            *(ptr as *mut *mut u8) = header.free_head;
            header.free_head = ptr;
            header.used -= 1;
            if header.used == 0 {
                unlink_slab(state, class, slab);
                if !was_full {
                    (*state).classes[class].partial -= 1;
                }
                let total = header.total;
                CLASS_SLABS[class].fetch_sub(1, Ordering::Relaxed);
                CLASS_BYTES[class].fetch_sub(total, Ordering::Relaxed);
                STATE.unlock();
                add_mapped(-(total as isize));
                munmap(base as *mut c_void, total);
                return;
            }
            if was_full {
                (*state).classes[class].partial += 1;
            }
            if slab != (*state).classes[class].head {
                unlink_slab(state, class, slab);
                insert_front(state, class, slab);
            }
            STATE.unlock();
        }
    }
}
