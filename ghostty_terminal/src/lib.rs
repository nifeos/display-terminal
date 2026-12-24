//! The calls of libghostty-vt that a terminal program needs to take bytes and read back the screen.

#![no_std]
#![deny(missing_docs)]

mod ffi;
#[cfg(test)]
mod tests;

use core::alloc::{GlobalAlloc, Layout};
use core::ffi::{c_int, c_void};
use core::marker::PhantomData;
use core::ptr::{null, null_mut};

/// The pixel size of a cell, width then height, as given to a resize. The size is only reported to
/// programs that ask, and used for images, and the terminal program will set it.
const CELL_SIZE_PIXELS: (u32, u32) = (8, 16);

/// Why the library refused a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The allocator gave no memory.
    OutOfMemory,
    /// Any other `GhosttyResult` code.
    Other(i32),
}

fn check(result: c_int) -> Result<(), Error> {
    match result {
        ffi::SUCCESS => Ok(()),
        ffi::OUT_OF_MEMORY => Err(Error::OutOfMemory),
        other => Err(Error::Other(other)),
    }
}

/// A Rust global allocator in the shape the library takes. It must outlive, unmoved, everything
/// made from it, which the borrows of [`Terminal`] and [`RenderState`] enforce.
pub struct Allocator {
    raw: ffi::Allocator,
}

impl Allocator {
    /// Makes the library allocate from `heap`.
    pub fn new<G: GlobalAlloc>(heap: &'static G) -> Self {
        Allocator {
            raw: ffi::Allocator {
                ctx: core::ptr::from_ref(heap).cast_mut().cast(),
                vtable: &const { vtable::<G>() },
            },
        }
    }
}

const fn vtable<G: GlobalAlloc>() -> ffi::AllocatorVtable {
    ffi::AllocatorVtable {
        alloc: alloc::<G>,
        resize: None,
        remap: None,
        free: free::<G>,
        reserved: [null(); 4],
    }
}

/// `alignment` is the base 2 logarithm of the byte alignment (`allocator.h`).
fn layout(len: usize, alignment: u8) -> Option<Layout> {
    let align = 1usize.checked_shl(alignment.into())?;
    Layout::from_size_align(len, align).ok()
}

unsafe extern "C" fn alloc<G: GlobalAlloc>(
    ctx: *mut c_void,
    len: usize,
    alignment: u8,
    _: usize,
) -> *mut c_void {
    let Some(layout) = layout(len, alignment) else {
        return null_mut();
    };
    if len == 0 {
        return core::ptr::without_provenance_mut(layout.align());
    }
    // SAFETY: the library passes back the `ctx` of `Allocator::new`, a `&'static G`, and the
    // layout is not empty.
    unsafe { (*ctx.cast::<G>()).alloc(layout).cast() }
}

unsafe extern "C" fn free<G: GlobalAlloc>(
    ctx: *mut c_void,
    memory: *mut c_void,
    len: usize,
    alignment: u8,
    _: usize,
) {
    if len == 0 {
        return;
    }
    if let Some(layout) = layout(len, alignment) {
        // SAFETY: `allocator.h`: `memory` came from `alloc` on this `ctx`, and `len` and
        // `alignment` are those it has now.
        unsafe { (*ctx.cast::<G>()).dealloc(memory.cast(), layout) }
    }
}

/// An owned library object and its destructor.
struct Owned<'a> {
    handle: ffi::Handle,
    free: unsafe extern "C" fn(ffi::Handle),
    allocator: PhantomData<&'a Allocator>,
}

impl<'a> Owned<'a> {
    fn new(
        allocator: &'a Allocator,
        free: unsafe extern "C" fn(ffi::Handle),
        new: impl FnOnce(*const ffi::Allocator, *mut ffi::Handle) -> c_int,
    ) -> Result<Self, Error> {
        let mut handle = null_mut();
        check(new(&allocator.raw, &mut handle))?;
        Ok(Owned {
            handle,
            free,
            allocator: PhantomData,
        })
    }
}

impl Drop for Owned<'_> {
    fn drop(&mut self) {
        // SAFETY: the handle came from the matching `_new` and is freed only here.
        unsafe { (self.free)(self.handle) }
    }
}

/// The state of a terminal: what the bytes written to it have put on its screen and scrollback.
pub struct Terminal<'a>(Owned<'a>);

impl<'a> Terminal<'a> {
    /// Makes a terminal of `columns` by `rows` cells, neither of them zero.
    pub fn new(allocator: &'a Allocator, columns: u16, rows: u16) -> Result<Self, Error> {
        if columns == 0 || rows == 0 {
            return Err(Error::Other(ffi::INVALID_VALUE));
        }
        Owned::new(allocator, ffi::ghostty_terminal_free, |a, out| {
            // SAFETY: `terminal.h`: the allocator outlives the terminal, the size is not zero.
            unsafe { ffi::ghostty_terminal_new(a, out, columns, rows) }
        })
        .map(Terminal)
    }

    /// Takes output of a program. Never fails; see [`Terminal::processing_failed`].
    pub fn write(&mut self, bytes: &[u8]) {
        // SAFETY: the handle is live and `bytes` is readable for its length.
        unsafe { ffi::ghostty_terminal_vt_write(self.0.handle, bytes.as_ptr(), bytes.len()) }
    }

    /// Changes the size to `columns` by `rows` cells, neither of them zero.
    pub fn resize(&mut self, columns: u16, rows: u16) -> Result<(), Error> {
        let (width, height) = CELL_SIZE_PIXELS;
        // SAFETY: the handle is live; the library rejects a zero size.
        check(unsafe { ffi::ghostty_terminal_resize(self.0.handle, columns, rows, width, height) })
    }

    /// Limits the memory of the scrollback. `usize::MAX` removes the limit.
    pub fn set_scrollback_limit_bytes(&mut self, limit: usize) -> Result<(), Error> {
        let value = core::ptr::from_ref(&limit).cast();
        // SAFETY: `terminal.h`: this option reads one `size_t`.
        check(unsafe {
            ffi::ghostty_terminal_set(self.0.handle, ffi::OPT_SCROLLBACK_MAX_BYTES, value)
        })
    }

    /// # Safety
    /// `T` must be the output type `terminal.h` documents for `data`.
    unsafe fn get<T>(&self, data: c_int, out: &mut T) -> Result<(), Error> {
        let out = core::ptr::from_mut(out).cast();
        // SAFETY: the handle is live, and the caller gave the type of `data`.
        check(unsafe { ffi::ghostty_terminal_get(self.0.handle, data, out) })
    }

    /// The byte limit of the scrollback, or `None` when there is none.
    pub fn scrollback_limit_bytes(&self) -> Result<Option<usize>, Error> {
        let mut limit = 0usize;
        // SAFETY: this datum is a `size_t`.
        match unsafe { self.get(ffi::DATA_SCROLLBACK_MAX_BYTES, &mut limit) } {
            Ok(()) => Ok(Some(limit)),
            Err(Error::Other(ffi::NO_VALUE)) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Whether any write so far failed to take effect in full.
    pub fn processing_failed(&self) -> bool {
        let mut failed = false;
        // SAFETY: this datum is a `bool`.
        let result = unsafe { self.get(ffi::DATA_VT_PROCESSING_ERROR, &mut failed) };
        result.is_err() || failed
    }
}

/// A copy of the screen of a [`Terminal`], as of the last update.
pub struct RenderState<'a> {
    state: Owned<'a>,
    rows: Owned<'a>,
    cells: Owned<'a>,
    /// The error of a failed update, after which the copy is incomplete.
    failed: Option<Error>,
}

impl<'a> RenderState<'a> {
    /// Makes an empty copy, which has no cells before the first update.
    pub fn new(allocator: &'a Allocator) -> Result<Self, Error> {
        let state = Owned::new(
            allocator,
            ffi::ghostty_render_state_free,
            // SAFETY: `render.h`: the allocator outlives the object.
            |a, out| unsafe { ffi::ghostty_render_state_new(a, out) },
        )?;
        let rows = Owned::new(
            allocator,
            ffi::ghostty_render_state_row_iterator_free,
            // SAFETY: as above.
            |a, out| unsafe { ffi::ghostty_render_state_row_iterator_new(a, out) },
        )?;
        let cells = Owned::new(
            allocator,
            ffi::ghostty_render_state_row_cells_free,
            // SAFETY: as above.
            |a, out| unsafe { ffi::ghostty_render_state_row_cells_new(a, out) },
        )?;
        Ok(RenderState {
            state,
            rows,
            cells,
            failed: None,
        })
    }

    /// Copies the screen of `terminal`, which clears its marks of what changed. After an error the
    /// copy is incomplete, so this and [`RenderState::walk`] give that error from then on.
    pub fn update(&mut self, terminal: &mut Terminal<'_>) -> Result<(), Error> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        // SAFETY: both handles are live, and neither type is shared between threads.
        let result = check(unsafe {
            ffi::ghostty_render_state_update(self.state.handle, terminal.0.handle)
        });
        self.failed = result.err();
        result
    }

    /// Calls `cell` with the row, column and text of every cell of the last update, in order. A
    /// cell with no text gives `""`, and a cluster over 128 bytes gives U+FFFD.
    pub fn walk(&mut self, mut cell: impl FnMut(u16, u16, &str)) -> Result<(), Error> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        let iterator = core::ptr::from_mut(&mut self.rows.handle).cast();
        // SAFETY: `render.h`: this datum fills a row iterator made by `_new`. It borrows the
        // state until the next update, which `&mut self` holds off.
        check(unsafe {
            ffi::ghostty_render_state_get(
                self.state.handle,
                ffi::RENDER_DATA_ROW_ITERATOR,
                iterator,
            )
        })?;
        let mut row = 0;
        // SAFETY: the iterator was just filled. `_next` visits every row, dirty or not.
        while unsafe { ffi::ghostty_render_state_row_iterator_next(self.rows.handle) } {
            let cells = core::ptr::from_mut(&mut self.cells.handle).cast();
            // SAFETY: the iterator is on a row, and this datum fills a cells object.
            check(unsafe {
                ffi::ghostty_render_state_row_get(self.rows.handle, ffi::ROW_DATA_CELLS, cells)
            })?;
            let mut column = 0;
            // SAFETY: the cells object was just filled.
            while unsafe { ffi::ghostty_render_state_row_cells_next(self.cells.handle) } {
                let mut bytes = [0u8; 128];
                let mut buffer = ffi::Buffer {
                    ptr: bytes.as_mut_ptr(),
                    cap: bytes.len(),
                    len: 0,
                };
                // SAFETY: the cells object is on a cell; `ptr` is writable for `cap` bytes.
                let result = unsafe {
                    ffi::ghostty_render_state_row_cells_get(
                        self.cells.handle,
                        ffi::CELLS_DATA_GRAPHEMES_UTF8,
                        core::ptr::from_mut(&mut buffer).cast(),
                    )
                };
                let text = bytes
                    .get(..buffer.len)
                    .filter(|_| result == ffi::SUCCESS)
                    .and_then(|text| core::str::from_utf8(text).ok());
                cell(row, column, text.unwrap_or("\u{FFFD}"));
                column += 1;
            }
            row += 1;
        }
        Ok(())
    }
}
