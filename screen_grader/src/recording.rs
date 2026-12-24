//! The recording format, which `recordings/README.md` describes.

// Named, so that a program without `std` can include this file.
use alloc::vec::Vec;

/// The magic `NVTR` and the version, 1.
const HEADER: &[u8] = b"NVTR\x01\x00";

#[derive(Debug, PartialEq, Eq)]
pub enum Event<'a> {
    /// Bytes that the program wrote.
    Output(&'a [u8]),
    /// One keystroke, which makes a checkpoint. Its bytes never go to the terminal.
    Keystroke,
}

/// Every event of a recording, or why it is not a whole recording.
pub fn events(recording: &[u8]) -> Result<Vec<Event<'_>>, &'static str> {
    let mut rest = recording
        .strip_prefix(HEADER)
        .ok_or("not a recording of version 1")?;
    let mut events = Vec::new();
    while let Some((&tag, tail)) = rest.split_first() {
        let (length, tail) = tail.split_first_chunk::<4>().ok_or("cut event")?;
        let length = u32::from_le_bytes(*length) as usize;
        let (bytes, tail) = tail.split_at_checked(length).ok_or("cut event")?;
        events.push(match tag {
            0 => Event::Output(bytes),
            1 => Event::Keystroke,
            _ => return Err("unknown event"),
        });
        rest = tail;
    }
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_recording() {
        let recording = b"NVTR\x01\x00\x00\x02\x00\x00\x00hi\x01\x01\x00\x00\x00q";
        assert_eq!(
            events(recording),
            Ok(vec![Event::Output(b"hi"), Event::Keystroke])
        );
    }

    #[test]
    fn refuses_a_malformed_recording() {
        for recording in [
            &b"NVTX\x01\x00"[..],
            b"NVTR\x02\x00",
            b"NVTR",
            b"NVTR\x01\x00\x00\x02\x00",
            b"NVTR\x01\x00\x00\x02\x00\x00\x00h",
            b"NVTR\x01\x00\x02\x00\x00\x00\x00",
        ] {
            assert!(events(recording).is_err(), "{recording:?}");
        }
    }
}
