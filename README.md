# display-terminal

nife's display terminal: a terminal drawn on a screen, full screen or in a window, built on
libghostty-vt.

## What is here

| file | what it is |
|---|---|
| `AGENTS.md` | the rules of the repository; `CLAUDE.md` links to it |
| `pins.toml` | each archive's version, SHA-256 and publisher's key |
| `script/fetch` | downloads, verifies and unpacks the pinned archives |
| `script/build-library` | builds libghostty-vt for one target and variant |
| `THIRD-PARTY-NOTICES.md` | the third-party code and data, and their license texts |
| `.github/workflows/hold.yml` | the check that holds a pull request for an architect |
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
The library lands in `work/lib/aarch64/lib/libghostty-vt.a`. For the three freestanding targets the
script counts the instructions on registers that the nife target lacks, writes the count to
`registers.txt`, and exits 1 when it is not zero.

## What the scripts need

x86_64 Linux, Python 3.12 or later with `cryptography`, and `rustc` with the `llvm-tools`
component, whose `llvm-objdump` checks the freestanding builds.

## BUGS

- The pinned compiler is the x86_64 Linux one, so nothing builds elsewhere.
- The riscv64 library has the medlow code model, so a program that links it must sit below 2 GiB.
- A killed build leaves its `zig-global-*` directory beside the output.
- Under `--system` Zig crashes when its global cache holds an archive of an optional package that
  the library does not use, so every build gets a new cache.

## License

MIT or Apache-2.0, at your option.

The notices of third-party code and data are in
[`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md).
