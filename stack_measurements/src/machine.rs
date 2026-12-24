//! What the program needs from each of the three targets: the start, a switch of stacks and two
//! system calls of Linux, which runs it directly or under QEMU's user mode.

use core::arch::{asm, global_asm};

// Linux enters `_start` with a stack aligned to 16.
#[cfg(target_arch = "x86_64")]
global_asm!(
    ".globl _start",
    "_start:",
    "and rsp, -16",
    "call {main}",
    // void on_stack(data: rdi, call: rsi, top: rdx)
    ".globl on_stack",
    "on_stack:",
    "push rbp",
    "mov rbp, rsp",
    "mov rsp, rdx",
    "call rsi",
    "mov rsp, rbp",
    "pop rbp",
    "ret",
    main = sym crate::main,
);

#[cfg(target_arch = "aarch64")]
global_asm!(
    ".globl _start",
    "_start:",
    "bl {main}",
    // void on_stack(data: x0, call: x1, top: x2)
    ".globl on_stack",
    "on_stack:",
    "stp x29, x30, [sp, #-16]!",
    "mov x29, sp",
    "mov sp, x2",
    "blr x1",
    "mov sp, x29",
    "ldp x29, x30, [sp], #16",
    "ret",
    main = sym crate::main,
);

#[cfg(target_arch = "riscv64")]
global_asm!(
    ".globl _start",
    "_start:",
    "call {main}",
    // void on_stack(data: a0, call: a1, top: a2)
    ".globl on_stack",
    "on_stack:",
    "addi sp, sp, -16",
    "sd ra, 8(sp)",
    "sd s0, 0(sp)",
    "mv s0, sp",
    "mv sp, a2",
    "jalr a1",
    "mv sp, s0",
    "ld ra, 8(sp)",
    "ld s0, 0(sp)",
    "addi sp, sp, 16",
    "ret",
    main = sym crate::main,
);

unsafe extern "C" {
    /// Calls `call(data)` with the stack pointer at `top`, which is aligned to 16.
    pub fn on_stack(data: *mut u8, call: extern "C" fn(*mut u8), top: *mut u8);
}

/// The number of bytes that the `write` system call took, or a negative error.
fn write_some(file_descriptor: u64, bytes: &[u8]) -> isize {
    let result: isize;
    #[cfg(target_arch = "x86_64")]
    // SAFETY: the `write` system call reads the bytes and clobbers `rcx` and `r11`.
    unsafe {
        asm!(
            "syscall",
            inlateout("rax") 1isize => result,
            in("rdi") file_descriptor,
            in("rsi") bytes.as_ptr(),
            in("rdx") bytes.len(),
            out("rcx") _,
            out("r11") _,
        );
    }
    #[cfg(target_arch = "aarch64")]
    // SAFETY: the `write` system call reads the bytes.
    unsafe {
        asm!(
            "svc #0",
            in("x8") 64u64,
            inlateout("x0") file_descriptor as isize => result,
            in("x1") bytes.as_ptr(),
            in("x2") bytes.len(),
        );
    }
    #[cfg(target_arch = "riscv64")]
    // SAFETY: the `write` system call reads the bytes.
    unsafe {
        asm!(
            "ecall",
            in("a7") 64u64,
            inlateout("a0") file_descriptor as isize => result,
            in("a1") bytes.as_ptr(),
            in("a2") bytes.len(),
        );
    }
    result
}

/// Writes every byte, or ends the program with 1.
pub fn write(file_descriptor: u64, mut bytes: &[u8]) {
    while !bytes.is_empty() {
        let written = usize::try_from(write_some(file_descriptor, bytes)).unwrap_or(0);
        match bytes.get(written..) {
            Some(rest) if written > 0 => bytes = rest,
            _ => exit(1),
        }
    }
}

pub fn exit(status: u64) -> ! {
    #[cfg(target_arch = "x86_64")]
    // SAFETY: the `exit_group` system call does not return.
    unsafe {
        asm!("syscall", in("rax") 231u64, in("rdi") status, options(noreturn))
    }
    #[cfg(target_arch = "aarch64")]
    // SAFETY: the `exit_group` system call does not return.
    unsafe {
        asm!("svc #0", in("x8") 94u64, in("x0") status, options(noreturn))
    }
    #[cfg(target_arch = "riscv64")]
    // SAFETY: the `exit_group` system call does not return.
    unsafe {
        asm!("ecall", in("a7") 94u64, in("a0") status, options(noreturn))
    }
}
