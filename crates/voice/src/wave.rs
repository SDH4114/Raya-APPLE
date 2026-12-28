//! Sound files, as voices write them.

/// The samples of a WAV file in mono with 16 bits, and how many there are a second.
pub fn read(bytes: &[u8]) -> Option<(Vec<f32>, usize)> {
    if bytes.get(..4)? != b"RIFF" {
        return None;
    }
    let number = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as usize);
    let (mut at, mut rate) = (12, 0);
    loop {
        let (name, length) = (bytes.get(at..at + 4)?, number(at + 4)?);
        at += 8;
        match name {
            b"fmt " => rate = number(at + 4)?,
            // Written into a pipe, its length may be unknown, and too large.
            b"data" => {
                let data = &bytes[at..bytes.len().min(at.saturating_add(length))];
                let samples = data.as_chunks().0.iter().map(|b| f32::from(i16::from_le_bytes(*b)) / 32_768.0).collect();
                return (rate > 0).then_some((samples, rate));
            }
            _ => (),
        }
        at = at.checked_add(length + length % 2)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_with_something_before_the_sound() {
        let mut file = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
        file.extend(22_050_u32.to_le_bytes());
        file.extend([0; 8]);
        file.extend(b"FLLR\x03\0\0\0abc\0data\xff\xff\xff\x7f\0\x40\0\xc0");
        assert_eq!(read(&file), Some((vec![0.5, -0.5], 22_050)));
        assert_eq!((read(b""), read(b"RIFF"), read(&file[..30])), (None, None, None));
    }
}
