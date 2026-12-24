# display-terminal

nife's display terminal: a terminal drawn on a screen, full screen or in a window, built on
libghostty-vt.

## What is here

| file | what it is |
|---|---|
| `AGENTS.md` | the rules of the repository; `CLAUDE.md` links to it |
| `pins.toml` | each archive's version, SHA-256 and publisher's key |
| `script/fetch` | downloads, verifies and unpacks the pinned archives |
| `THIRD-PARTY-NOTICES.md` | the third-party code and data, and their license texts |
| `ruff.toml`, `_typos.toml` | the lint settings |
| `.gitignore` | the directories that builds write |
| `LICENSE-APACHE`, `LICENSE-MIT` | the license texts |

## How to fetch

```sh
script/fetch work/dl work/unpack
```

It downloads into `work/dl` what is not there yet, checks each archive's SHA-256 and signature, and
unpacks into `work/unpack`, which must not hold them already.

## What the scripts need

x86_64 Linux and Python 3.12 or later with `cryptography`.

## BUGS

- The pinned compiler is the x86_64 Linux one.

## License

MIT or Apache-2.0, at your option.

The notices of third-party code and data are in
[`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md).
