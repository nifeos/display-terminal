# Heap measurements

`heap_measurements` printed this file, with the library that `pins.toml` pins, built with `--target x86_64 --mode ReleaseSafe --features render-state`.

Default scrollback limit: 10000 bytes. Every size is in bytes.

## Creation

| grid | peak live | committed |
|---|---|---|
| 80x24 | 1726872 | 3244032 |
| 240x40 | 2196992 | 3244032 |
| 64x150 | 2261067 | 3244032 |

## Recordings at 80x24

| recording | allocations | largest request | peak live | committed | fits 8 MiB |
|---|---|---|---|---|---|
| emacs | 57 | 397248 | 3322112 | 6488064 | yes |
| htop | 76 | 397248 | 3336416 | 6488064 | yes |
| less | 54 | 397248 | 3321672 | 6488064 | yes |
| mc | 77 | 397248 | 3341609 | 6488064 | yes |
| nano | 75 | 397248 | 3332168 | 6488064 | yes |
| ncurses-test | 50 | 397248 | 3317312 | 6488064 | yes |
| nvim | 81 | 397248 | 3332216 | 6488064 | yes |
| tmux | 78 | 397248 | 3325360 | 6488064 | yes |
| top | 53 | 397248 | 3321696 | 6488064 | yes |
| vim | 67 | 397248 | 3323592 | 6488064 | yes |
| vttest-1 | 67 | 397248 | 1807512 | 3244032 | yes |
| vttest-2 | 77 | 397248 | 1808232 | 3244032 | yes |
| vttest-8 | 68 | 397248 | 1807656 | 3244032 | yes |
| all | 880 | 397248 | 3341609 | 6488064 | yes |

## Floods of 20000000 bytes

Each write is one fill of a buffer of 65536 bytes with whole items.

| grid | scrollback limit | flood | largest request | peak live | committed at half | committed at the end | processed | fits 8 MiB |
|---|---|---|---|---|---|---|---|---|
| 80x24 | default | plain | 397248 | 1727512 | 3244032 | 3244032 | yes | yes |
| 80x24 | default | color | 2228448 | 6344216 | 12976128 | 12976128 | yes | yes |
| 80x24 | default | marks | 2846032 | 7473626 | 12976128 | 12976128 | no | no |
| 80x24 | 0 | plain | 397248 | 1726872 | 3244032 | 3244032 | yes | yes |
| 80x24 | 0 | color | 508128 | 2395448 | 3244032 | 3244032 | yes | yes |
| 80x24 | 0 | marks | 1139952 | 3797096 | 6488064 | 6488064 | yes | yes |
| 80x24 | 4194304 | plain | 397248 | 4115120 | 6488064 | 6488064 | yes | yes |
| 80x24 | 4194304 | color | 2228448 | 6344216 | 12976128 | 12976128 | yes | yes |
| 80x24 | 4194304 | marks | 2846032 | 7473626 | 12976128 | 12976128 | no | no |
| 240x40 | default | plain | 397248 | 2197632 | 3244032 | 3244032 | yes | yes |
| 240x40 | default | color | 2227312 | 7867104 | 12976128 | 12976128 | yes | yes |
| 240x40 | default | marks | 2892096 | 8159954 | 12976128 | 12976128 | no | no |
| 240x40 | 0 | plain | 397248 | 2196992 | 3244032 | 3244032 | yes | yes |
| 240x40 | 0 | color | 2227312 | 5639792 | 6488064 | 6488064 | yes | yes |
| 240x40 | 0 | marks | 1574448 | 4694696 | 6488064 | 6488064 | yes | yes |
| 240x40 | 4194304 | plain | 397248 | 4585240 | 6488064 | 6488064 | yes | yes |
| 240x40 | 4194304 | color | 2227312 | 7867104 | 12976128 | 12976128 | yes | yes |
| 240x40 | 4194304 | marks | 2892096 | 8159954 | 12976128 | 12976128 | no | no |
| 64x150 | default | plain | 397248 | 2261707 | 3244032 | 3244032 | yes | yes |
| 64x150 | default | color | 2228416 | 7824267 | 12976128 | 12976128 | yes | yes |
| 64x150 | default | marks | 2884944 | 8154553 | 12976128 | 12976128 | no | yes |
| 64x150 | 0 | plain | 397248 | 2261067 | 3244032 | 3244032 | yes | yes |
| 64x150 | 0 | color | 2228416 | 5595851 | 6488064 | 6488064 | yes | yes |
| 64x150 | 0 | marks | 1573488 | 4692776 | 6488064 | 6488064 | yes | yes |
| 64x150 | 4194304 | plain | 397248 | 4649315 | 6488064 | 6488064 | yes | yes |
| 64x150 | 4194304 | color | 2228416 | 7824267 | 12976128 | 12976128 | yes | yes |
| 64x150 | 4194304 | marks | 2884944 | 8154553 | 12976128 | 12976128 | no | yes |
