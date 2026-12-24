# Stack measurements for riscv64

`stack_measurements` printed this file, with the library that `pins.toml` pins, built with `--target riscv64 --mode ReleaseSafe --features render-state`; the figure of `walk` holds the frames of the closure that hashes the cells.

Hash of the screens at 80x24: `60c5f4e178ba12ee`.

| grid | call | stack in bytes | note |
|---|---|---|---|
| 80x24 | create | 8736 |  |
| 80x24 | write | 38152 | vttest-1 |
| 80x24 | screen | 2608 | less |
| 80x24 | walk | 416 | emacs |
| 80x24 | resize and back | 11440 |  |
| 80x24 | flood plain | 24544 |  |
| 80x24 | flood color | 31504 |  |
| 80x24 | flood marks | 27024 | not processed |
| 80x24 | flood mixed | 32736 |  |
| 240x40 | create | 8736 |  |
| 240x40 | write | 38152 | vttest-1 |
| 240x40 | screen | 2608 | less |
| 240x40 | walk | 416 | emacs |
| 240x40 | resize and back | 11296 |  |
| 240x40 | flood plain | 24544 |  |
| 240x40 | flood color | 31504 |  |
| 240x40 | flood marks | 27024 | not processed |
| 240x40 | flood mixed | 32736 |  |
