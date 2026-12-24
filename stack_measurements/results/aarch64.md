# Stack measurements for aarch64

`stack_measurements` printed this file, with the library that `pins.toml` pins, built with `--target aarch64 --mode ReleaseSafe --features render-state`; the figure of `walk` holds the frames of the closure that hashes the cells.

Hash of the screens at 80x24: `60c5f4e178ba12ee`.

| grid | call | stack in bytes | note |
|---|---|---|---|
| 80x24 | create | 8784 |  |
| 80x24 | write | 37872 | vttest-1 |
| 80x24 | screen | 2400 | less |
| 80x24 | walk | 400 | emacs |
| 80x24 | resize and back | 11232 |  |
| 80x24 | flood plain | 24432 |  |
| 80x24 | flood color | 31280 |  |
| 80x24 | flood marks | 26704 | not processed |
| 80x24 | flood mixed | 32400 |  |
| 240x40 | create | 8784 |  |
| 240x40 | write | 37872 | vttest-1 |
| 240x40 | screen | 2400 | less |
| 240x40 | walk | 400 | emacs |
| 240x40 | resize and back | 11104 |  |
| 240x40 | flood plain | 24432 |  |
| 240x40 | flood color | 31280 |  |
| 240x40 | flood marks | 26704 | not processed |
| 240x40 | flood mixed | 32400 |  |
