use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use potoo_kalimat_interpreter::{Host, Interpreter, Value, parse};

struct CountingAllocator;

static TRACK: AtomicBool = AtomicBool::new(false);
static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);

fn record_allocation() {
    if TRACK.load(Ordering::Relaxed) {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
    }
}

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record_allocation();
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record_allocation();
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        record_allocation();
        unsafe { System.realloc(ptr, layout, size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[derive(Default)]
struct Capture(Option<Value>);

impl Host for Capture {
    fn write_output(&mut self, values: &[Value], _: bool) -> Result<(), String> {
        self.0 = values.first().cloned();
        Ok(())
    }
}

#[test]
fn repeated_method_calls_do_not_clone_the_full_method_definition() {
    let program = parse(
        "class A\nreplies to f(x)\nend\nreply A self to f(x)\nreturn x\nend\na = A new\nfor i = 1 to 10000\nv = a:f(i)\nloop\nprint v\n",
    )
    .unwrap();
    let mut interpreter = Interpreter::new(Capture::default());
    TRACK.store(true, Ordering::Relaxed);
    let result = interpreter.run(&program);
    TRACK.store(false, Ordering::Relaxed);
    result.unwrap();
    assert_eq!(interpreter.host().0, Some(Value::Number(10000.0)));
    let allocations = ALLOCATIONS.load(Ordering::Relaxed);
    assert!(
        allocations < 80_000,
        "method calls made {allocations} allocations"
    );
}
