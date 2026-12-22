//! The SigLIP label vocabulary file (`labels.bin`, VLBL format).

use std::io::{self, Read};
#[cfg(test)]
use std::io::Write;

const MAGIC: [u8; 4] = *b"VLBL";

#[derive(Debug, Clone)]
pub(crate) struct Labels {
    pub dim: u16,
    pub entries: Vec<(String, Vec<f32>)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Tag<'a> {
    pub label: &'a str,
    pub score: f32,
}

pub(crate) fn read<R: Read>(reader: &mut R) -> io::Result<Labels> {
    let mut magic = [0u8; 4];
    reader.read_exact(&mut magic)?;
    if magic != MAGIC {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "this is not a label file",
        ));
    }

    let dim = u16::from_le_bytes(read_array::<2>(reader)?);
    let count = u32::from_le_bytes(read_array::<4>(reader)?);
    if dim == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the label file declares no dimension",
        ));
    }
    if count > 1_000_000 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the label file declares too many labels",
        ));
    }

    let mut entries = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let name_len = u16::from_le_bytes(read_array::<2>(reader)?) as usize;
        let mut name = vec![0u8; name_len];
        reader.read_exact(&mut name)?;
        let mut vector = Vec::with_capacity(dim as usize);
        for _ in 0..dim {
            vector.push(f32::from_le_bytes(read_array::<4>(reader)?));
        }
        entries.push((
            String::from_utf8(name)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "a label is not UTF-8"))?,
            vector,
        ));
    }
    Ok(Labels { dim, entries })
}

#[cfg(test)]
pub(crate) fn write<W: Write>(writer: &mut W, labels: &Labels) -> io::Result<()> {
    writer.write_all(&MAGIC)?;
    writer.write_all(&labels.dim.to_le_bytes())?;
    writer.write_all(&(labels.entries.len() as u32).to_le_bytes())?;
    for (name, vector) in &labels.entries {
        if vector.len() != labels.dim as usize {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "a label vector does not match the declared dimension",
            ));
        }
        let name = name.as_bytes();
        writer.write_all(&(name.len() as u16).to_le_bytes())?;
        writer.write_all(name)?;
        for value in vector {
            writer.write_all(&value.to_le_bytes())?;
        }
    }
    writer.flush()
}

fn read_array<const N: usize>(reader: &mut impl Read) -> io::Result<[u8; N]> {
    let mut bytes = [0u8; N];
    reader.read_exact(&mut bytes)?;
    Ok(bytes)
}

#[derive(Debug, Default)]
pub(crate) struct Vocabulary {
    pub(crate) entries: Vec<(String, Vec<f32>)>,
    pub(crate) dim: u16,
}

impl Vocabulary {
    pub(crate) fn load_from(path: &std::path::Path) -> Option<Self> {
        let file = std::fs::File::open(path).ok()?;
        let Labels { dim, entries } = read(&mut std::io::BufReader::new(file)).ok()?;
        (!entries.is_empty()).then_some(Self { entries, dim })
    }

    pub(crate) fn top(&self, vector: &[f32], count: usize) -> Vec<Tag<'_>> {
        if vector.len() != self.dim as usize {
            return Vec::new();
        }
        let mut scored: Vec<Tag<'_>> = self
            .entries
            .iter()
            .map(|(label, candidate)| Tag {
                label,
                score: candidate.iter().zip(vector).map(|(a, b)| a * b).sum(),
            })
            .collect();
        scored.sort_by(|left, right| {
            right
                .score
                .partial_cmp(&left.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| left.label.cmp(right.label))
        });
        scored.truncate(count);
        scored
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_round_trip_and_rank_closest_first() {
        let labels = Labels {
            dim: 3,
            entries: vec![
                ("a cat".into(), vec![1.0, 0.0, 0.0]),
                ("a dog".into(), vec![0.0, 1.0, 0.0]),
                ("an animal".into(), vec![0.5, 0.5, 0.0]),
            ],
        };
        let mut bytes = Vec::new();
        write(&mut bytes, &labels).unwrap();
        let parsed = read(&mut bytes.as_slice()).unwrap();
        assert_eq!(parsed.dim, 3);
        let vocab = Vocabulary {
            entries: parsed.entries,
            dim: parsed.dim,
        };
        let tags = vocab.top(&[1.0, 0.0, 0.0], 2);
        assert_eq!(tags[0].label, "a cat");
        assert_eq!(tags[1].label, "an animal");
        assert!(vocab.top(&[1.0], 5).is_empty());
    }

    #[test]
    fn a_bad_magic_is_refused() {
        assert!(read(&mut b"nope".as_slice()).is_err());
    }
}
