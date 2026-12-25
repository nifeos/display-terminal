//! The Kani proof of the safe layer's two pure conversions of library values.
//!
//! It covers `check`, which maps every `GhosttyResult` code to `Error`, and `layout`, which maps the
//! library allocator's length and base-2 logarithm of alignment to a Rust `Layout`. The pinned
//! library is outside what Kani reads: the FFI calls, the allocator callbacks, the screen walk and
//! the rest of the safe layer are not proved. The harness names are provisional.

use core::alloc::Layout;
use core::ffi::c_int;

use super::{Error, check, ffi, layout};

/// Proves that `check` maps every `GhosttyResult` code to its `Error`.
///
/// Falsification: attested 2026-12-25 UTC. The planted wrong mapping for an allocation refusal
/// failed at `assertion failed: checked == Err(Error::OutOfMemory)`.
#[kani::proof]
fn check_maps_every_result_code() {
    assert!(ffi::SUCCESS != ffi::OUT_OF_MEMORY);
    let result: c_int = kani::any();
    let checked = check(result);
    if result == ffi::SUCCESS {
        kani::cover!(checked == Ok(()));
        assert!(checked == Ok(()));
    } else if result == ffi::OUT_OF_MEMORY {
        kani::cover!(checked == Err(Error::OutOfMemory));
        assert!(checked == Err(Error::OutOfMemory));
    } else {
        kani::cover!(checked == Err(Error::Other(result)));
        assert!(checked == Err(Error::Other(result)));
    }
}

/// Proves that `layout` agrees with `Layout::from_size_align`.
///
/// Falsification: attested 2026-12-25 UTC. The planted wrong length in the layout conversion
/// failed at `assertion failed: found == Some(expected)`.
#[kani::proof]
fn layout_agrees_with_layout_from_size_align() {
    let len: usize = kani::any();
    let alignment: u8 = kani::any();
    let found = layout(len, alignment);
    match 1usize.checked_shl(alignment.into()) {
        None => {
            kani::cover!(found.is_none());
            assert!(found.is_none());
        }
        Some(align) => match Layout::from_size_align(len, align) {
            Err(_) => {
                kani::cover!(found.is_none());
                assert!(found.is_none());
            }
            Ok(expected) => {
                kani::cover!(found == Some(expected));
                assert!(found == Some(expected));
            }
        },
    }
}
