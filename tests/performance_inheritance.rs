use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local! {
    static COUNTS: Cell<Option<(usize, usize)>> = const { Cell::new(None) };
}
struct CountingAllocator;
fn record(size: usize) {
    let _ = COUNTS.try_with(|counts| {
        if let Some((calls, bytes)) = counts.get() {
            counts.set(Some((calls + 1, bytes + size)));
        }
    });
}
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record(layout.size());
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record(layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        record(size);
        unsafe { System.realloc(pointer, layout, size) }
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) }
    }
}
#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;
fn measure<T>(work: impl FnOnce() -> T) -> (T, (usize, usize)) {
    COUNTS.with(|counts| counts.set(Some((0, 0))));
    let value = work();
    let counts = COUNTS.with(|counts| counts.replace(None).unwrap());
    (value, counts)
}

use potoo_kalimat_interpreter::{Host, Interpreter, parse};
struct EmptyHost;
impl Host for EmptyHost {}
#[test]
fn shared_base_classes_are_validated_once() {
    let mut source = String::from("class A0\nend\nclass B0\nend\n");
    for level in 1..=12 {
        for name in ['A', 'B'] {
            source.push_str(&format!(
                "class {name}{level}\nbuilt on A{}, B{}\nend\n",
                level - 1,
                level - 1
            ));
        }
    }
    source.push_str("a = A12 new\n");
    let program = parse(&source).unwrap();
    let (result, counts) = measure(|| Interpreter::new(EmptyHost).run(&program));
    result.unwrap();
    eprintln!("Kalimat inheritance validation: {counts:?}");
    assert!(
        counts.0 < 500,
        "inheritance validation allocated {} times",
        counts.0
    );
}

#[test]
fn shared_base_validation_still_rejects_cycles_and_missing_classes() {
    for (source, expected) in [
        (
            "class A\nbuilt on B\nend\nclass B\nbuilt on A\nend\na = A new",
            "inheritance cycle",
        ),
        (
            "class A\nbuilt on Missing\nend\na = A new",
            "undefined base class",
        ),
    ] {
        let program = parse(source).unwrap();
        let error = Interpreter::new(EmptyHost)
            .run(&program)
            .unwrap_err()
            .to_string();
        assert!(error.contains(expected), "{error}");
    }
}
