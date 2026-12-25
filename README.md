# display-terminal

nife's display terminal: a terminal drawn on a screen, full screen or in a window, built on
libghostty-vt.

## What is here

| file | what it is |
|---|---|
| `AGENTS.md` | the rules of the repository; `CLAUDE.md` links to it |
| `pins.toml` | each archive's version, SHA-256 and publisher's key |
| `.kani-version` | the Kani version that proves the safe layer's conversions |
| `script/fetch` | downloads, verifies and unpacks the pinned archives |
| `script/build-library` | builds libghostty-vt for one target and variant |
| `Cargo.toml`, `Cargo.lock` | the Rust workspace, four members |
| `rust-toolchain.toml` | the pinned Rust toolchain, its bare targets and `llvm-tools` |
| `ghostty_terminal/build.rs` | links the library under `LIBGHOSTTY_VT_DIRECTORY` |
| `ghostty_terminal/src/ffi.rs` | the declarations, and the test of them against the headers |
| `ghostty_terminal/src/lib.rs` | `Allocator`, `Terminal`, `Screen`, `Error`: the safe layer |
| `ghostty_terminal/src/tests.rs` | the tests of the safe layer |
| `ghostty_terminal/src/verification.rs` | the Kani proof of `check` and `layout` |
| `recordings/` | recordings of terminal programs and the screens expected of them |
| `heap_measurements/src/main.rs` | the cases of the heap measurement and its tables |
| `heap_measurements/src/counting_heap.rs` | the heap under measurement, which counts |
| `heap_measurements/src/flood.rs` | the generated floods |
| `heap_measurements/results.md` | the measured figures, as the program printed them |
| `stack_measurements/src/main.rs` | the cases of the stack measurement and its table |
| `stack_measurements/src/meter.rs` | the painted stack that measures a call |
| `stack_measurements/src/machine.rs` | the start, the switch of stacks and the system calls of each target |
| `stack_measurements/results/` | the measured figures of each target, as the program printed them |
| `screen_grader/src/recording.rs` | the recording format |
| `screen_grader/src/reference.rs` | the manifest and the expected screens |
| `screen_grader/src/main.rs` | the replay, the comparison, the known misses and the report |
| `THIRD-PARTY-NOTICES.md` | the third-party code and data, and their license texts |
| `.github/workflows/hold.yml` | the check that holds a pull request for an architect |
| `.github/workflows/check.yml` | the checks that lint, build the library, test, grade, prove the safe layer's conversions, and compare the heap and the stack with the measured figures |
| `script/requirements.txt` | the Python tools of the check, with the hashes of their wheels |
| `ruff.toml`, `_typos.toml` | the lint settings |
| `.gitignore` | the directories that builds write |
| `LICENSE-APACHE`, `LICENSE-MIT` | the license texts |

## How to fetch and build

```sh
script/fetch work/dl work/unpack
script/build-library work/unpack work/lib/aarch64 \
    --target aarch64 --mode ReleaseSafe --features render-state
```

It downloads into `work/dl` what is not there yet, checks each archive's SHA-256 and signature, and
unpacks into `work/unpack`, which must not hold them already.

The targets are `host`, `aarch64`, `riscv64` and `x86_64`; `--help` lists the modes and features.
The library lands in `work/lib/aarch64/lib/libghostty-vt.a`. The `x86_64` and `aarch64` libraries are
built with the red zone off, from a copy of the unpacked source with the line
`vt_c.red_zone = false;` added to its `src/build/GhosttyZig.zig`; the unpacked source is not
changed. For the three freestanding targets the script counts the instructions on registers that
the nife target lacks, writes the count to `registers.txt`, and exits 1 when it is not zero.

## The crate

`ghostty_terminal` is a `no_std` crate over the calls of libghostty-vt that a terminal program needs
to take bytes and read back the screen. `LIBGHOSTTY_VT_DIRECTORY` is the absolute path of a prefix
that `script/build-library` wrote. To build the library for the host and test the crate, after the
fetch:

```sh
script/build-library work/unpack work/lib/host --target host --mode ReleaseSafe --features render-state
LIBGHOSTTY_VT_DIRECTORY=$PWD/work/lib/host ZIG=$(echo $PWD/work/unpack/zig/*/zig) cargo test
```

The test of the declarations compiles a C file with `ZIG`.

The freestanding x86_64 library takes the pages of a terminal from the caller's allocator. The same
tests run against it on x86_64 Linux:

```sh
script/build-library work/unpack work/lib/x86_64 --target x86_64 --mode ReleaseSafe --features render-state
LIBGHOSTTY_VT_DIRECTORY=$PWD/work/lib/x86_64 RUSTFLAGS="-C relocation-model=static" ZIG=$(echo $PWD/work/unpack/zig/*/zig) cargo test --target x86_64-unknown-linux-gnu
```

For a bare target, build the library for it, name the matching Rust target, and pick the crate with
`-p`, because `screen_grader` and `heap_measurements` need `std`:

```sh
script/build-library work/unpack work/lib/aarch64 --target aarch64 --mode ReleaseSafe --features render-state
LIBGHOSTTY_VT_DIRECTORY=$PWD/work/lib/aarch64 cargo build -p ghostty_terminal --target aarch64-unknown-none-softfloat
```

The Rust targets for `riscv64` and `x86_64` are `riscv64imac-unknown-none-elf` and
`x86_64-unknown-none`.

## How to prove

The Kani proof covers the two pure conversions of library values in `ghostty_terminal/src/lib.rs`:
`check`, which maps every `GhosttyResult` code to `Error`, and `layout`, which maps the library
allocator's length and base-2 logarithm of alignment to a Rust `Layout`. The pinned library is
outside what Kani reads, and its FFI calls, the allocator callbacks, the screen walk and the rest
of the safe layer are not proved.

With the host library built:

```sh
cargo install --locked kani-verifier --version "$(cat .kani-version)"
cargo kani setup
LIBGHOSTTY_VT_DIRECTORY=$PWD/work/lib/host cargo kani -p ghostty_terminal
```

The `library (host)` check of `.github/workflows/check.yml` runs the proof.

## How to grade

`screen_grader` replays each recording in [`recordings/`](recordings/README.md) through the crate
and compares the text of each graded screen with the expected one. With the host library built:

```sh
LIBGHOSTTY_VT_DIRECTORY=$PWD/work/lib/host cargo run -p screen_grader -- recordings
```

It exits 0 only when the screens that differ are exactly the ones in `KNOWN_MISSES`, each in exactly
the rows listed there, with its reason.

## How to measure the heap

`heap_measurements` prints what the freestanding x86_64 library takes from its heap:

```sh
script/build-library work/unpack work/lib/x86_64 --target x86_64 --mode ReleaseSafe --features render-state
LIBGHOSTTY_VT_DIRECTORY=$PWD/work/lib/x86_64 RUSTFLAGS="-C relocation-model=static" cargo run --release --locked -p heap_measurements --target x86_64-unknown-linux-gnu -- recordings > heap_measurements/results.md
```

A pull request that changes a pin runs it and commits the new figures. `fits 8 MiB` says whether the
case runs under a heap of 8,388,608 bytes without a refusal. `processed` is `no` when the library
did not process all the output, which can happen without a refusal, so the figures of that row are
not those of the whole flood.

## How to measure the stack

`stack_measurements` prints how much stack each call of the library takes. It is a Linux process
built for a bare target, with the library for that target. For x86_64:

```sh
script/build-library work/unpack work/lib/x86_64 --target x86_64 --mode ReleaseSafe --features render-state
LIBGHOSTTY_VT_DIRECTORY=$PWD/work/lib/x86_64 RUSTFLAGS="-C relocation-model=static" cargo run --release --locked -p stack_measurements --target x86_64-unknown-none > stack_measurements/results/x86_64.md
```

For `aarch64` and `riscv64`, build the library and name the Rust target of each, leave out
`RUSTFLAGS`, and set `CARGO_TARGET_AARCH64_UNKNOWN_NONE_SOFTFLOAT_RUNNER=qemu-aarch64` or
`CARGO_TARGET_RISCV64IMAC_UNKNOWN_NONE_ELF_RUNNER=qemu-riscv64`, which run it under QEMU's user
mode. A pull request that changes a pin or the Rust toolchain commits the new figures.

`not processed` means that the library did not process all of the flood, so that figure is not one
of the whole flood. The calls ran with the heap `memory_region_heap`. With a heap that uses more
stack, every figure but that of `walk` can be higher.

## What the scripts need

x86_64 Linux, Python 3.12 or later with `cryptography`, and `rustc` with the `llvm-tools`
component, whose `llvm-objdump` checks the freestanding builds. `rustup` installs both, with
`clippy` and `rustfmt`, from `rust-toolchain.toml`. The stack measurement for `aarch64` and
`riscv64` also needs `qemu-user`.

`script/requirements.txt` pins `cryptography` and the lint tools for the check, with hashes for
Python 3.14 on x86_64 Linux. With another Python, install `cryptography` yourself.

## BUGS

- A terminal that has ended keeps its memory, about 1.6 MB or more, until the program ends, so the
  program should restart.
- A full heap can end the program inside `Terminal::write`, so the heap needs a cap that ordinary
  use does not reach, and a supervisor that restarts the program
  ([nifeos/nife#5222](https://github.com/nifeos/nife/issues/5222)).
- The host library takes the pages of a terminal from the system and not from the caller's
  allocator, so the allocation tests cover pages only against the freestanding x86_64 library.
- The heap is measured for x86_64 only. The figures for aarch64 and riscv64 are not known.
- The stack is measured by painting, which does not see a word that a call skips below its deepest
  write, so a figure can be a little low.
- The pinned compiler is the x86_64 Linux one, so nothing builds elsewhere.
- The riscv64 library has the medlow code model, so a program that links it must sit below 2 GiB.
- A killed build leaves its `zig-global-*` and `libghostty-vt-source-*` directories beside the
  output.
- Under `--system` Zig crashes when its global cache holds an archive of an optional package that
  the library does not use, so every build gets a new cache.
- The Kani proof covers only `check` and `layout`; the library calls, the allocator callbacks and
  the rest of the safe layer are not proved. Each proof was seen to fail once, by hand, and nothing
  replays the faults.

## License

MIT or Apache-2.0, at your option.

The notices of third-party code and data are in
[`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md).
