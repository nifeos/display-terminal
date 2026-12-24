//! Stack depth by painting: fill a stack with a pattern, run a call on it and see how deep the
//! pattern was overwritten.

use crate::machine::on_stack;
use core::cell::UnsafeCell;

const STACK_SIZE_BYTES: usize = 1 << 20;
const STACK_SIZE_WORDS: usize = STACK_SIZE_BYTES / 8;
const PAINT: u64 = 0xa5a5_5a5a_c3c3_3c3c;

#[repr(C, align(16))]
struct Stack(UnsafeCell<[u64; STACK_SIZE_WORDS]>);

// SAFETY: there is one thread.
unsafe impl Sync for Stack {}

static STACK: Stack = Stack(UnsafeCell::new([0; STACK_SIZE_WORDS]));

/// Paints from the word `from` to the top.
fn paint(from: usize) {
    for at in from..STACK_SIZE_WORDS {
        // SAFETY: inside the array, and nothing is running on it: there is one thread, and `work`
        // has returned or has not started.
        unsafe { STACK.0.get().cast::<u64>().add(at).write_volatile(PAINT) }
    }
}

/// Paints the whole stack, which has to happen before the first measurement.
pub fn prepare() {
    paint(0);
}

extern "C" fn call<F: FnOnce()>(data: *mut u8) {
    // SAFETY: `measure_stack_size_bytes` passes a pointer to its live `Option<F>`.
    if let Some(work) = unsafe { (*data.cast::<Option<F>>()).take() } {
        work();
    }
}

/// The bytes of stack that `work` used, with nothing subtracted. `work` must not call this,
/// because both would use the one stack.
pub fn measure_stack_size_bytes<F: FnOnce()>(work: F) -> usize {
    let mut work = Some(work);
    let base = STACK.0.get().cast::<u64>();
    // SAFETY: the top of the stack is aligned to 16, and `call::<F>` gets the pointer it expects.
    // Nothing else is on this stack: there is one thread, and no `work` measures again.
    // `call::<F>` does not unwind, because a panic ends the program.
    unsafe {
        on_stack(
            (&raw mut work).cast(),
            call::<F>,
            base.add(STACK_SIZE_WORDS).cast(),
        );
    }
    let untouched_words = (0..STACK_SIZE_WORDS)
        // SAFETY: inside the array, and the work has returned.
        .take_while(|&at| unsafe { base.add(at).read_volatile() } == PAINT)
        .count();
    assert!(untouched_words > 0, "the measured stack overflowed");
    paint(untouched_words);
    (STACK_SIZE_WORDS - untouched_words) * 8
}
