use serde::Deserialize;
use std::collections::HashMap;

/// Count only the bytes in selected files, including partially shared pieces.
#[derive(Deserialize)]
pub struct Progress {
    pub piece_length: u64,
    pub pieces: Vec<bool>,
    pub sizes: Vec<u64>,
    pub priorities: HashMap<usize, u8>,
}

impl Progress {
    pub fn selected_bytes(&self) -> Result<u64, &'static str> {
        if self.piece_length == 0 {
            return Err("Invalid piece length");
        }
        let mut offset = 0u64;
        let mut downloaded = 0;
        for (index, &size) in self.sizes.iter().enumerate() {
            let end = offset.checked_add(size).ok_or("Invalid torrent size")?;
            if self.priorities.get(&index) != Some(&0) {
                while offset < end {
                    let piece = usize::try_from(offset / self.piece_length)
                        .map_err(|_| "Invalid piece index")?;
                    let n = (self.piece_length - offset % self.piece_length).min(end - offset);
                    if *self.pieces.get(piece).ok_or("Missing piece status")? {
                        downloaded += n;
                    }
                    offset += n;
                }
            }
            offset = end;
        }
        if offset.div_ceil(self.piece_length) != self.pieces.len() as u64 {
            return Err("Unexpected piece count");
        }
        Ok(downloaded)
    }
}

#[test]
fn shared_pieces_and_partial_tail() {
    let mut p = Progress {
        piece_length: 8,
        pieces: vec![true, false, true],
        sizes: vec![3, 0, 11, 5],
        priorities: HashMap::from([(0, 0), (3, 0)]),
    };
    assert_eq!(p.selected_bytes(), Ok(5));
    p.priorities = HashMap::from([(2, 0)]);
    assert_eq!(p.selected_bytes(), Ok(6));
    p.priorities.clear();
    assert_eq!(p.selected_bytes(), Ok(11));
    p.pieces.pop();
    assert!(p.selected_bytes().is_err());
}
