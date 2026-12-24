//! The generated floods. No `std` and no `alloc`, so that the measurement of the stack can
//! include this file.

use core::fmt::Write;

#[derive(Clone, Copy)]
pub enum Flood {
    /// Numbered lines of text.
    Plain,
    /// Every cell in another 24-bit color.
    Color,
    /// Every cell a letter with four combining marks, every tenth cell with its own hyperlink.
    Marks,
    /// Text, CSI, OSC and DCS sequences with parameters from a fixed seed. Every fill starts at the
    /// seed, so a second fill repeats the sequence of the first.
    #[allow(dead_code, reason = "only stack_measurements writes it")]
    Mixed,
}

/// The next number below `bound`, from the xorshift state `random`.
fn below(random: &mut u64, bound: u64) -> u64 {
    *random ^= *random << 13;
    *random ^= *random >> 7;
    *random ^= *random << 17;
    *random % bound
}

fn mixed(out: &mut Chunk<'_>, random: &mut u64) -> core::fmt::Result {
    let (a, b) = (below(random, 300), below(random, 300));
    match below(random, 4) {
        0 => write!(out, "word {a} \u{e9}\u{4e16} {b}\r\n"),
        1 => {
            let last = b"@ABCDEFGHJKLMPSTXZdfghlmnrsu"[below(random, 28) as usize];
            let private = ["", "?", ">"][below(random, 3) as usize];
            write!(out, "\x1b[{private}{a};{b}{}", char::from(last))
        }
        2 => write!(out, "\x1b]{};title {b}\x07", below(random, 120)),
        _ => write!(out, "\x1bP{a};{b}$qm\x1b\\"),
    }
}

struct Chunk<'a> {
    buffer: &'a mut [u8],
    length_bytes: usize,
}

impl Write for Chunk<'_> {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        let end = self.length_bytes + text.len();
        let space = self.buffer.get_mut(self.length_bytes..end);
        space
            .ok_or(core::fmt::Error)?
            .copy_from_slice(text.as_bytes());
        self.length_bytes = end;
        Ok(())
    }
}

impl Flood {
    fn item(self, out: &mut Chunk<'_>, n: u64, random: &mut u64) -> core::fmt::Result {
        let letter = char::from(b'a' + (n % 26) as u8);
        match self {
            Flood::Plain => write!(out, "line {n} the quick brown fox jumps over the dog\r\n"),
            Flood::Color => {
                let [blue, green, red, ..] = n.to_le_bytes();
                write!(out, "\x1b[38;2;{red};{green};{blue}m{letter}")
            }
            Flood::Marks => {
                let cell = format_args!("{letter}\u{301}\u{302}\u{303}\u{304}");
                if n.is_multiple_of(10) {
                    write!(
                        out,
                        "\x1b]8;;https://example.com/{n}\x1b\\{cell}\x1b]8;;\x1b\\"
                    )
                } else {
                    write!(out, "{cell}")
                }
            }
            Flood::Mixed => mixed(out, random),
        }
    }

    /// Fills `buffer` with whole items, numbered from `next`, and gives the length used.
    pub fn fill(self, next: &mut u64, buffer: &mut [u8]) -> usize {
        let mut out = Chunk {
            buffer,
            length_bytes: 0,
        };
        let mut random = 0x9e37_79b9_7f4a_7c15;
        loop {
            let whole_bytes = out.length_bytes;
            if self.item(&mut out, *next, &mut random).is_err() {
                return whole_bytes;
            }
            *next += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_whole_items_that_follow_one_another() {
        for (flood, last) in [
            (Flood::Plain, "dog\r\n"),
            (Flood::Color, "\x1b[38;2;0;0;5mf"),
            (Flood::Marks, "\u{304}"),
        ] {
            let (mut next, mut first, mut second) = (0, [0; 90], [0; 90]);
            let first_bytes = flood.fill(&mut next, &mut first);
            assert!(first[..first_bytes].ends_with(last.as_bytes()), "{next}");
            let second_bytes = flood.fill(&mut next, &mut second);
            let mut larger = [0; 1000];
            flood.fill(&mut 0, &mut larger);
            let both = [&first[..first_bytes], &second[..second_bytes]].concat();
            assert_eq!(both, larger[..both.len()]);
        }
    }
}
