use serde::Deserialize;
use std::{
    fs::File,
    io::{self, Read, Write},
    path::PathBuf,
};
use tempfile::NamedTempFile;

#[derive(Deserialize)]
pub struct Merge {
    pub chunk_paths: Vec<PathBuf>,
    pub output_path: PathBuf,
    pub expected_size: u64,
    pub expected_chunk_sizes: Option<Vec<u64>>,
}

impl Merge {
    pub fn run(&self) -> io::Result<()> {
        self.publish(true)
    }

    pub fn publish(&self, replace: bool) -> io::Result<()> {
        let dir = self
            .output_path
            .parent()
            .unwrap_or(std::path::Path::new("."));
        std::fs::create_dir_all(dir)?;
        let mut total = 0u64;
        let mut sizes = Vec::with_capacity(self.chunk_paths.len());
        for (i, path) in self.chunk_paths.iter().enumerate() {
            let size = path.metadata()?.len();
            if (size == 0 && self.expected_size > 0)
                || self
                    .expected_chunk_sizes
                    .as_ref()
                    .and_then(|v| v.get(i))
                    .is_some_and(|&n| n != size)
            {
                return Err(io::Error::other(format!(
                    "Chunk size mismatch for {}",
                    path.display()
                )));
            }
            sizes.push(size);
            total = total
                .checked_add(size)
                .ok_or_else(|| io::Error::other("File too large"))?;
        }
        if self.expected_size > 0 && total != self.expected_size {
            return Err(io::Error::other("Merged file size mismatch"));
        }
        let mut out = NamedTempFile::new_in(dir)?;
        let mut buf = vec![0; 1024 * 1024];
        for (path, size) in self.chunk_paths.iter().zip(sizes) {
            let mut file = File::open(path)?;
            let mut left = size;
            while left > 0 {
                let n = left.min(buf.len() as u64) as usize;
                file.read_exact(&mut buf[..n])?;
                out.write_all(&buf[..n])?;
                left -= n as u64;
            }
            if file.read(&mut buf[..1])? != 0 {
                return Err(io::Error::other("Chunk grew during merge"));
            }
        }
        out.as_file().sync_all()?;
        if replace {
            out.persist(&self.output_path)?;
        } else {
            out.persist_noclobber(&self.output_path)?;
        }
        Ok(())
    }
}

#[test]
fn ordered_atomic_merge() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a");
    let b = dir.path().join("b");
    let output = dir.path().join("out");
    std::fs::write(&a, b"12").unwrap();
    std::fs::write(&b, b"345").unwrap();
    std::fs::write(&output, b"original").unwrap();
    let mut m = Merge {
        chunk_paths: vec![b, a],
        output_path: output.clone(),
        expected_size: 5,
        expected_chunk_sizes: Some(vec![2, 3]),
    };
    assert!(m.run().is_err());
    assert_eq!(std::fs::read(&output).unwrap(), b"original");
    m.expected_chunk_sizes = Some(vec![3, 2]);
    assert!(m.publish(false).is_err());
    assert_eq!(std::fs::read(&output).unwrap(), b"original");
    m.run().unwrap();
    assert_eq!(std::fs::read(output).unwrap(), b"34512");
}
