//! The calls of libghostty-vt that a terminal program needs to take bytes and read back the screen.

#![no_std]
#![deny(missing_docs)]

mod ffi;
#[cfg(test)]
mod tests;

use core::alloc::{GlobalAlloc, Layout};
use core::cell::Cell;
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
/// made from it, which the borrow of [`Terminal`] enforces.
///
/// It is neither `Send` nor `Sync`, because of its pointers and `Cell`s, and must stay so: the note
/// of a refusal is read and written without synchronization.
pub struct Allocator {
    /// What the library sees. Its context is the address of this `Allocator`.
    raw: ffi::Allocator,
    /// The `&'static G` of [`Allocator::new`].
    heap: *const c_void,
    /// Set when the heap gives no memory. Calls of [`Terminal`] clear and read it.
    refused: Cell<bool>,
}

impl Allocator {
    /// Makes the library allocate from `heap`.
    pub fn new<G: GlobalAlloc>(heap: &'static G) -> Self {
        Allocator {
            raw: ffi::Allocator {
                // `Owned::new` sets it, once the address is held still by a borrow.
                ctx: Cell::new(null_mut()),
                vtable: &const { vtable::<G>() },
            },
            heap: core::ptr::from_ref(heap).cast(),
            refused: Cell::new(false),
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
    // SAFETY: the library passes back the `ctx` that `Owned::new` set, the address of an
    // `Allocator` that stays borrowed while anything made from it lives.
    let allocator = unsafe { &*ctx.cast::<Allocator>() };
    let Some(layout) = layout(len, alignment) else {
        if len != 0 {
            allocator.refused.set(true);
        }
        return null_mut();
    };
    if len == 0 {
        return core::ptr::without_provenance_mut(layout.align());
    }
    // SAFETY: `heap` is the `&'static G` of `Allocator::new`, and the layout is not empty.
    let memory = unsafe { (*allocator.heap.cast::<G>()).alloc(layout) };
    if memory.is_null() {
        allocator.refused.set(true);
    }
    memory.cast()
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
        // SAFETY: as in `alloc`.
        let allocator = unsafe { &*ctx.cast::<Allocator>() };
        // SAFETY: `allocator.h`: `memory` came from `alloc` on this `ctx`, and `len` and
        // `alignment` are those it has now.
        unsafe { (*allocator.heap.cast::<G>()).dealloc(memory.cast(), layout) }
    }
}

/// An owned library object, and its destructor if it may still be called.
struct Owned<'a> {
    handle: ffi::Handle,
    free: Option<unsafe extern "C" fn(ffi::Handle)>,
    allocator: PhantomData<&'a Allocator>,
}

impl<'a> Owned<'a> {
    fn new(
        allocator: &'a Allocator,
        free: unsafe extern "C" fn(ffi::Handle),
        new: impl FnOnce(*const ffi::Allocator, *mut ffi::Handle) -> c_int,
    ) -> Result<Self, Error> {
        let mut handle = null_mut();
        let context = core::ptr::from_ref(allocator).cast_mut().cast();
        allocator.raw.ctx.set(context);
        check(new(&allocator.raw, &mut handle))?;
        Ok(Owned {
            handle,
            free: Some(free),
            allocator: PhantomData,
        })
    }
}

impl Drop for Owned<'_> {
    fn drop(&mut self) {
        if let Some(free) = self.free {
            // SAFETY: the handle came from the matching `_new` and is freed only here.
            unsafe { free(self.handle) }
        }
    }
}

/// The state of a terminal: what the bytes written to it have put on its screen and scrollback.
pub struct Terminal<'a> {
    /// The copy that [`Terminal::screen`] reads, made on its first call.
    copy: Option<RenderState<'a>>,
    library: Owned<'a>,
    allocator: &'a Allocator,
    /// The error that ended the terminal, after which it can only be dropped.
    failed: Option<Error>,
}

impl<'a> Terminal<'a> {
    /// Makes a terminal of `columns` by `rows` cells, neither of them zero.
    pub fn new(allocator: &'a Allocator, columns: u16, rows: u16) -> Result<Self, Error> {
        if columns == 0 || rows == 0 {
            return Err(Error::Other(ffi::INVALID_VALUE));
        }
        let library = Owned::new(allocator, ffi::ghostty_terminal_free, |a, out| {
            // SAFETY: `terminal.h`: the allocator outlives the terminal, the size is not zero.
            unsafe { ffi::ghostty_terminal_new(a, out, columns, rows) }
        })?;
        Ok(Terminal {
            copy: None,
            library,
            allocator,
            failed: None,
        })
    }

    /// The error that ended the terminal, if one did.
    fn usable(&self) -> Result<(), Error> {
        self.failed.map_or(Ok(()), Err)
    }

    /// Makes a library call that changes the terminal. Refused memory ends the terminal, whatever
    /// the call reports, and so does an error. An ended terminal is not passed to the library.
    fn change(&mut self, call: impl FnOnce(ffi::Handle) -> c_int) -> Result<(), Error> {
        self.usable()?;
        self.allocator.refused.set(false);
        let reported = call(self.library.handle);
        let result = if self.allocator.refused.get() {
            Err(Error::OutOfMemory)
        } else {
            check(reported)
        };
        if let Err(error) = result {
            self.failed = Some(error);
            self.copy = None;
            // Dropping the terminal must not pass it to the library either.
            self.library.free = None;
        }
        result
    }

    /// Takes output of a program. Returns no error; see [`Terminal::processing_failed`].
    ///
    /// When the allocator refuses memory during a write, the terminal has ended, as after a
    /// failed [`Terminal::resize`]: this does nothing from then on, and the program should restart.
    /// A full heap can also end the program inside this call, so give the heap a cap that ordinary
    /// use does not reach, and have a supervisor restart the program.
    pub fn write(&mut self, bytes: &[u8]) {
        // The error is kept, and the other calls give it.
        let _ = self.change(|terminal| {
            // SAFETY: the handle is live and `bytes` is readable for its length.
            unsafe { ffi::ghostty_terminal_vt_write(terminal, bytes.as_ptr(), bytes.len()) }
            ffi::SUCCESS
        });
    }

    /// Changes the size to `columns` by `rows` cells, neither of them zero.
    ///
    /// A zero size is refused and changes nothing. When the allocator refuses memory, or the
    /// library gives another error, the terminal has ended and can then only be dropped: this,
    /// [`Terminal::screen`] and the calls for the scrollback limit give that error from then on,
    /// and [`Terminal::write`] does nothing. The memory of an ended terminal stays taken until the
    /// program ends, about 1.6 MB or more, so the program should restart.
    pub fn resize(&mut self, columns: u16, rows: u16) -> Result<(), Error> {
        self.usable()?;
        if columns == 0 || rows == 0 {
            return Err(Error::Other(ffi::INVALID_VALUE));
        }
        let (width, height) = CELL_SIZE_PIXELS;
        self.change(|terminal| {
            // SAFETY: the handle is live, and the size is not zero.
            unsafe { ffi::ghostty_terminal_resize(terminal, columns, rows, width, height) }
        })
    }

    /// Limits the scrollback to about `maximum` bytes. This is an estimate: the library prunes
    /// whole pages, of about 400 KB each, so the default of 10,000 bytes is rounded up to one page.
    /// Zero disables the scrollback, and `usize::MAX` removes the limit. Refused memory or an
    /// error ends the terminal, as at [`Terminal::resize`].
    pub fn set_maximum_scrollback_size_bytes(&mut self, maximum: usize) -> Result<(), Error> {
        let value = core::ptr::from_ref(&maximum).cast();
        self.change(|terminal| {
            // SAFETY: `terminal.h`: this option reads one `size_t`.
            unsafe { ffi::ghostty_terminal_set(terminal, ffi::OPT_SCROLLBACK_MAX_BYTES, value) }
        })
    }

    /// # Safety
    /// `T` must be the output type `terminal.h` documents for `data`.
    unsafe fn get<T>(&self, data: c_int, out: &mut T) -> Result<(), Error> {
        let out = core::ptr::from_mut(out).cast();
        // SAFETY: the handle is live, and the caller gave the type of `data`.
        check(unsafe { ffi::ghostty_terminal_get(self.library.handle, data, out) })
    }

    /// The limit that [`Terminal::set_maximum_scrollback_size_bytes`] set, or the default, or
    /// `None` when there is no limit. Gives the error that ended the terminal, if one did.
    pub fn maximum_scrollback_size_bytes(&self) -> Result<Option<usize>, Error> {
        self.usable()?;
        let mut limit = 0usize;
        // SAFETY: this datum is a `size_t`.
        match unsafe { self.get(ffi::DATA_SCROLLBACK_MAX_BYTES, &mut limit) } {
            Ok(()) => Ok(Some(limit)),
            Err(Error::Other(ffi::NO_VALUE)) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Whether any write so far failed to take effect in full. `true` once the terminal has ended.
    pub fn processing_failed(&self) -> bool {
        if self.failed.is_some() {
            return true;
        }
        let mut failed = false;
        // SAFETY: this datum is a `bool`.
        let result = unsafe { self.get(ffi::DATA_VT_PROCESSING_ERROR, &mut failed) };
        result.is_err() || failed
    }

    /// Brings the copy of the screen up to date and gives it to read.
    ///
    /// The terminal owns the copy because the library copies only the rows marked as changed, and
    /// clears the marks: a copy that read two terminals, or one of two copies of one terminal,
    /// could show an old screen without an error. After an error the copy is dropped, and the next
    /// call makes a new one, which copies every row. Refused memory gives [`Error::OutOfMemory`]
    /// and ends nothing. Gives the error that ended the terminal, if one did.
    pub fn screen(&mut self) -> Result<Screen<'_>, Error> {
        self.usable()?;
        self.allocator.refused.set(false);
        let copy = match self.copy.take() {
            Some(copy) => Ok(copy),
            None => RenderState::new(self.allocator),
        };
        let copy = copy.and_then(|copy| {
            // SAFETY: both handles are live, and neither type is shared between threads.
            check(unsafe {
                ffi::ghostty_render_state_update(copy.state.handle, self.library.handle)
            })?;
            Ok(copy)
        });
        if self.allocator.refused.get() {
            return Err(Error::OutOfMemory);
        }
        let copy = self.copy.insert(copy?);
        Ok(Screen {
            state: copy.state.handle,
            rows: &mut copy.rows.handle,
            cells: &mut copy.cells.handle,
        })
    }
}

/// The library's copy of a screen, and the two objects that read it.
struct RenderState<'a> {
    state: Owned<'a>,
    rows: Owned<'a>,
    cells: Owned<'a>,
}

impl<'a> RenderState<'a> {
    fn new(allocator: &'a Allocator) -> Result<Self, Error> {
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
        Ok(RenderState { state, rows, cells })
    }
}

/// The screen of a [`Terminal`], as [`Terminal::screen`] found it. It borrows the terminal.
pub struct Screen<'t> {
    state: ffi::Handle,
    rows: &'t mut ffi::Handle,
    cells: &'t mut ffi::Handle,
}

impl Screen<'_> {
    /// Calls `cell` with the row, column and text of every cell, in order. A cell with no text
    /// gives `""`, and so does the column after a wide character. A cluster over 128 bytes gives
    /// U+FFFD.
    pub fn walk(&mut self, mut cell: impl FnMut(u16, u16, &str)) -> Result<(), Error> {
        let iterator = core::ptr::from_mut(self.rows).cast();
        // SAFETY: `render.h`: this datum fills a row iterator made by `_new`. It borrows the
        // state until the next update, which the borrow of the terminal holds off.
        check(unsafe {
            ffi::ghostty_render_state_get(self.state, ffi::RENDER_DATA_ROW_ITERATOR, iterator)
        })?;
        let mut row = 0;
        // SAFETY: the iterator was just filled. `_next` visits every row, dirty or not.
        while unsafe { ffi::ghostty_render_state_row_iterator_next(*self.rows) } {
            let cells = core::ptr::from_mut(self.cells).cast();
            // SAFETY: the iterator is on a row, and this datum fills a cells object.
            check(unsafe {
                ffi::ghostty_render_state_row_get(*self.rows, ffi::ROW_DATA_CELLS, cells)
            })?;
            let mut column = 0;
            // SAFETY: the cells object was just filled.
            while unsafe { ffi::ghostty_render_state_row_cells_next(*self.cells) } {
                let mut bytes = [0u8; 128];
                let mut buffer = ffi::Buffer {
                    ptr: bytes.as_mut_ptr(),
                    cap: bytes.len(),
                    len: 0,
                };
                // SAFETY: the cells object is on a cell; `ptr` is writable for `cap` bytes.
                let result = unsafe {
                    ffi::ghostty_render_state_row_cells_get(
                        *self.cells,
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

/// Give `value` back.
pub fn unchanged(value: u16) -> u16 {
    return value;
}
