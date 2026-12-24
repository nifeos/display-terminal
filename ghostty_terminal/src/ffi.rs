//! The part of `include/ghostty/vt` that the safe layer calls. The test at the end holds the
//! constants, layouts and C signatures to the headers. The Rust signatures are read against the
//! headers by hand.

use core::cell::Cell;
use core::ffi::{c_int, c_void};

/// `GhosttyTerminal`, `GhosttyRenderState` and the two row handles.
pub type Handle = *mut c_void;

pub const SUCCESS: c_int = 0; // GHOSTTY_SUCCESS
pub const OUT_OF_MEMORY: c_int = -1; // GHOSTTY_OUT_OF_MEMORY
pub const INVALID_VALUE: c_int = -2; // GHOSTTY_INVALID_VALUE
pub const NO_VALUE: c_int = -4; // GHOSTTY_NO_VALUE
pub const OPT_SCROLLBACK_MAX_BYTES: c_int = 28; // GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES
pub const DATA_VT_PROCESSING_ERROR: c_int = 33; // GHOSTTY_TERMINAL_DATA_VT_PROCESSING_ERROR
pub const DATA_SCROLLBACK_MAX_BYTES: c_int = 34; // GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_BYTES
pub const RENDER_DATA_ROW_ITERATOR: c_int = 4; // GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR
pub const ROW_DATA_CELLS: c_int = 3; // GHOSTTY_RENDER_STATE_ROW_DATA_CELLS
pub const CELLS_DATA_GRAPHEMES_UTF8: c_int = 9; // GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_UTF8

/// `GhosttyAllocatorVtable`
#[repr(C)]
pub struct AllocatorVtable {
    pub alloc: unsafe extern "C" fn(*mut c_void, usize, u8, usize) -> *mut c_void,
    pub resize:
        Option<unsafe extern "C" fn(*mut c_void, *mut c_void, usize, u8, usize, usize) -> bool>,
    pub remap: Option<
        unsafe extern "C" fn(*mut c_void, *mut c_void, usize, u8, usize, usize) -> *mut c_void,
    >,
    pub free: unsafe extern "C" fn(*mut c_void, *mut c_void, usize, u8, usize),
    pub reserved: [*const c_void; 4],
}

/// `GhosttyAllocator`
#[repr(C)]
pub struct Allocator {
    pub ctx: Cell<*mut c_void>,
    pub vtable: *const AllocatorVtable,
}

/// `GhosttyBuffer`
#[repr(C)]
pub struct Buffer {
    pub ptr: *mut u8,
    pub cap: usize,
    pub len: usize,
}

unsafe extern "C" {
    pub fn ghostty_terminal_new(a: *const Allocator, t: *mut Handle, c: u16, r: u16) -> c_int;
    pub fn ghostty_terminal_free(t: Handle);
    pub fn ghostty_terminal_vt_write(t: Handle, data: *const u8, len: usize);
    pub fn ghostty_terminal_resize(t: Handle, c: u16, r: u16, width: u32, height: u32) -> c_int;
    pub fn ghostty_terminal_set(t: Handle, option: c_int, value: *const c_void) -> c_int;
    pub fn ghostty_terminal_get(t: Handle, data: c_int, out: *mut c_void) -> c_int;
    pub fn ghostty_render_state_new(a: *const Allocator, s: *mut Handle) -> c_int;
    pub fn ghostty_render_state_free(s: Handle);
    pub fn ghostty_render_state_update(s: Handle, t: Handle) -> c_int;
    pub fn ghostty_render_state_get(s: Handle, data: c_int, out: *mut c_void) -> c_int;
    pub fn ghostty_render_state_row_iterator_new(a: *const Allocator, i: *mut Handle) -> c_int;
    pub fn ghostty_render_state_row_iterator_free(i: Handle);
    pub fn ghostty_render_state_row_iterator_next(i: Handle) -> bool;
    pub fn ghostty_render_state_row_get(i: Handle, data: c_int, out: *mut c_void) -> c_int;
    pub fn ghostty_render_state_row_cells_new(a: *const Allocator, c: *mut Handle) -> c_int;
    pub fn ghostty_render_state_row_cells_free(c: Handle);
    pub fn ghostty_render_state_row_cells_next(c: Handle) -> bool;
    pub fn ghostty_render_state_row_cells_get(c: Handle, data: c_int, out: *mut c_void) -> c_int;
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use core::mem::{offset_of, size_of};
    use std::{env, format, fs, path::Path, process::Command, string::String};

    /// Written out by hand from the headers. C refuses a second prototype of another type.
    const PROTOTYPES: &str = "
GhosttyResult ghostty_terminal_new(const GhosttyAllocator* allocator, GhosttyTerminal* terminal,
                                   uint16_t cols, uint16_t rows);
void ghostty_terminal_free(GhosttyTerminal terminal);
void ghostty_terminal_vt_write(GhosttyTerminal terminal, const uint8_t* data, size_t len);
GhosttyResult ghostty_terminal_resize(GhosttyTerminal terminal, uint16_t cols, uint16_t rows,
                                      uint32_t cell_width_px, uint32_t cell_height_px);
GhosttyResult ghostty_terminal_set(GhosttyTerminal terminal, GhosttyTerminalOption option,
                                   const void* value);
GhosttyResult ghostty_terminal_get(GhosttyTerminal terminal, GhosttyTerminalData data, void* out);
GhosttyResult ghostty_render_state_new(const GhosttyAllocator* allocator,
                                       GhosttyRenderState* state);
void ghostty_render_state_free(GhosttyRenderState state);
GhosttyResult ghostty_render_state_update(GhosttyRenderState state, GhosttyTerminal terminal);
GhosttyResult ghostty_render_state_get(GhosttyRenderState state, GhosttyRenderStateData data,
                                       void* out);
GhosttyResult ghostty_render_state_row_iterator_new(
    const GhosttyAllocator* allocator, GhosttyRenderStateRowIterator* out_iterator);
void ghostty_render_state_row_iterator_free(GhosttyRenderStateRowIterator iterator);
bool ghostty_render_state_row_iterator_next(GhosttyRenderStateRowIterator iterator);
GhosttyResult ghostty_render_state_row_get(GhosttyRenderStateRowIterator iterator,
                                           GhosttyRenderStateRowData data, void* out);
GhosttyResult ghostty_render_state_row_cells_new(const GhosttyAllocator* allocator,
                                                 GhosttyRenderStateRowCells* out_cells);
void ghostty_render_state_row_cells_free(GhosttyRenderStateRowCells cells);
bool ghostty_render_state_row_cells_next(GhosttyRenderStateRowCells cells);
GhosttyResult ghostty_render_state_row_cells_get(GhosttyRenderStateRowCells cells,
                                                 GhosttyRenderStateRowCellsData data, void* out);
";

    macro_rules! layout {
        ($c:ident, $rust:ty, $name:literal, $($field:ident),+) => {
            $c += &format!("_Static_assert(sizeof({}) == {}, \"size\");\n", $name, size_of::<$rust>());
            $($c += &format!(
                "_Static_assert(offsetof({}, {}) == {}, \"offset\");\n",
                $name, stringify!($field), offset_of!($rust, $field)
            );)+
        };
    }

    #[test]
    fn constants_and_layouts_match_the_headers() {
        let mut c = String::from("#include <stddef.h>\n#include <ghostty/vt.h>\n");
        for (name, value) in [
            ("GHOSTTY_SUCCESS", SUCCESS),
            ("GHOSTTY_OUT_OF_MEMORY", OUT_OF_MEMORY),
            ("GHOSTTY_INVALID_VALUE", INVALID_VALUE),
            ("GHOSTTY_NO_VALUE", NO_VALUE),
            (
                "GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES",
                OPT_SCROLLBACK_MAX_BYTES,
            ),
            (
                "GHOSTTY_TERMINAL_DATA_VT_PROCESSING_ERROR",
                DATA_VT_PROCESSING_ERROR,
            ),
            (
                "GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_BYTES",
                DATA_SCROLLBACK_MAX_BYTES,
            ),
            (
                "GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR",
                RENDER_DATA_ROW_ITERATOR,
            ),
            ("GHOSTTY_RENDER_STATE_ROW_DATA_CELLS", ROW_DATA_CELLS),
            (
                "GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_UTF8",
                CELLS_DATA_GRAPHEMES_UTF8,
            ),
        ] {
            c += &format!("_Static_assert({name} == {value}, \"value\");\n");
        }
        layout!(c, Allocator, "GhosttyAllocator", ctx, vtable);
        layout!(
            c,
            AllocatorVtable,
            "GhosttyAllocatorVtable",
            alloc,
            resize,
            remap,
            free,
            reserved
        );
        layout!(c, Buffer, "GhosttyBuffer", ptr, cap, len);
        for name in [
            "GhosttyResult",
            "GhosttyTerminalOption",
            "GhosttyTerminalData",
            "GhosttyRenderStateData",
            "GhosttyRenderStateRowData",
            "GhosttyRenderStateRowCellsData",
        ] {
            let size = size_of::<c_int>();
            c += &format!("_Static_assert(sizeof({name}) == {size}, \"size\");\n");
        }
        for name in [
            "GhosttyTerminal",
            "GhosttyRenderState",
            "GhosttyRenderStateRowIterator",
            "GhosttyRenderStateRowCells",
        ] {
            let size = size_of::<Handle>();
            c += &format!("_Static_assert(sizeof({name}) == {size}, \"size\");\n");
        }
        c += PROTOTYPES;
        let out = Path::new(env!("OUT_DIR"));
        let source = out.join("ghostty_terminal_layout.c");
        fs::write(&source, c).unwrap();
        let zig = env::var("ZIG").expect("set ZIG to the zig that script/fetch unpacked");
        let prefix = env::var("LIBGHOSTTY_VT_DIRECTORY")
            .expect("set LIBGHOSTTY_VT_DIRECTORY to a prefix written by script/build-library");
        let cache = out.join("zig-cache");
        // `zig cc -fsyntax-only` fails on any file, so this compiles to an object.
        let output = Command::new(zig)
            .args(["cc", "-c", "-o"])
            .arg(out.join("ghostty_terminal_layout.o"))
            .arg(format!("-I{prefix}/include"))
            .arg(&source)
            .env("ZIG_GLOBAL_CACHE_DIR", &cache)
            .env("ZIG_LOCAL_CACHE_DIR", &cache)
            .output()
            .unwrap();
        let diagnostics = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{diagnostics}");
    }
}
