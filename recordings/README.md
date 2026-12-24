# Recordings of terminal programs

A copy of `crates/video_terminal/recordings/` in nifeos/nife at
[`10670e0fc4`](https://github.com/nifeos/nife/tree/10670e0fc4ad96daf477a1096fe89dba060d480a/crates/video_terminal/recordings).
The recordings and screens are byte for byte the same. They are captured data, so no one edits them
to tidy them: they show the prompt, user and host of the machine they were captured on, as nife's
public copy does, and stay that way. The rows of `manifest.toml` lack the `matches` keys, which
count the matches of nife's engine, and its header comment is written for this repository.

One session is a recording, its expected screens and its row in `manifest.toml`, which says what
ran, under which `TERM` and how many checkpoints it has. The three move together.

## The recording, `<name>.rec`

```text
bytes 0..4   the magic "NVTR"
bytes 4..6   version, u16 little-endian, currently 1
then events to the end of the file, each:
    0x00  u32 little-endian length, that many bytes   output the program wrote
    0x01  u32 little-endian length, that many bytes   one keystroke the user sent
```

Each keystroke is a checkpoint: the screen after all the output before it. The terminal starts with
80 columns and 24 rows, and a program may switch it to 132 columns. The keystroke itself never goes
to the terminal.

## The expected screens, `<name>.expected.txt`

Each graded checkpoint is a line that begins with `@ checkpoint `, then the rows of the screen as
text, with trailing blanks trimmed and control characters as blanks. A wide character is followed by
a blank for its second column. Colors, attributes and the cursor are not recorded. A session of `kind = "vttest"` grades only the checkpoints that its
`screens` list numbers.

The screens are the output of `alacritty_terminal` 0.26.0, generated on 2026-10-28 (UTC), except
these, which follow the recorded bytes instead:

- `htop` checkpoint 5: the help screen says `s: trace syscalls with strace`, as the recording does.
- `vim`, `nvim`, `less` and `nano` checkpoint 0: one cell holds `e` and U+0301 (a combining acute),
  which the generator dropped.
- `vttest-2` screens 2.7 and 2.9: the text sits inside the scrolling region, rows 12 and 13.
  `alacritty_terminal` 0.26.0 lets `ESC[24A` move the cursor out of the region in origin mode.

## Recording

The recorder,
[`xtask/src/vt_replay.rs`](https://github.com/nifeos/nife/blob/10670e0fc4ad96daf477a1096fe89dba060d480a/xtask/src/vt_replay.rs),
and the program behind the `ncurses-test` session,
[`ncurses_screen_test.c`](https://github.com/nifeos/nife/blob/10670e0fc4ad96daf477a1096fe89dba060d480a/crates/video_terminal/recordings/ncurses_screen_test.c),
stay in nife. The generator of the expected screens was not kept, and generating a session's
screens again loses its corrections.
