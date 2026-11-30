use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;

use anyhow::Result;

use crate::config::Paths;

const SEAL_AT: u64 = 1 << 30;
pub const LEVEL: i32 = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Location {
    pub pack_id: u32,
    pub offset: u64,
    pub len: u32,
}

pub struct PackWriter {
    paths: Paths,
    pack_id: u32,
    file: File,
    offset: u64,
}

impl PackWriter {
    pub fn open(paths: &Paths, start_pack: u32) -> Result<Self> {
        let mut pack_id = start_pack;
        loop {
            let path = paths.pack_file(pack_id);
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            if size < SEAL_AT {
                let file = OpenOptions::new().create(true).append(true).open(&path)?;
                return Ok(Self {
                    paths: paths.clone(),
                    pack_id,
                    file,
                    offset: size,
                });
            }
            pack_id += 1;
        }
    }

    #[cfg(test)]
    pub fn append(&mut self, body: &[u8]) -> Result<Location> {
        let compressed = zstd::encode_all(body, LEVEL)?;
        self.append_compressed(&compressed)
    }

    pub fn append_compressed(&mut self, compressed: &[u8]) -> Result<Location> {
        if self.offset >= SEAL_AT {
            self.roll()?;
        }
        self.file.write_all(compressed)?;
        let loc = Location {
            pack_id: self.pack_id,
            offset: self.offset,
            len: compressed.len() as u32,
        };
        self.offset += compressed.len() as u64;
        Ok(loc)
    }

    pub fn flush(&mut self) -> Result<()> {
        self.file.flush()?;
        Ok(())
    }

    fn roll(&mut self) -> Result<()> {
        self.file.flush()?;
        self.pack_id += 1;
        self.file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.paths.pack_file(self.pack_id))?;
        self.offset = 0;
        Ok(())
    }
}

#[derive(Clone)]
pub struct PackReader {
    paths: Paths,
}

impl PackReader {
    pub fn new(paths: &Paths) -> Self {
        Self {
            paths: paths.clone(),
        }
    }

    pub fn read(&self, loc: Location) -> Result<String> {
        let mut file = File::open(self.path(loc.pack_id))?;
        file.seek(SeekFrom::Start(loc.offset))?;
        let mut buf = vec![0u8; loc.len as usize];
        file.read_exact(&mut buf)?;
        let raw = zstd::decode_all(&buf[..])?;
        Ok(String::from_utf8(raw)?)
    }

    fn path(&self, pack_id: u32) -> PathBuf {
        self.paths.pack_file(pack_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_records() {
        let dir = std::env::temp_dir().join(format!("onubik-pack-{}", std::process::id()));
        let paths = Paths::new(&dir);
        paths.ensure().unwrap();
        let bodies = [
            "ঢাকা বাংলাদেশের রাজধানী।".to_string(),
            "Rust is a systems language.".to_string(),
            "x".repeat(50_000),
        ];
        let mut locs = Vec::new();
        {
            let mut w = PackWriter::open(&paths, 1).unwrap();
            for b in &bodies {
                locs.push(w.append(b.as_bytes()).unwrap());
            }
            w.flush().unwrap();
        }
        let r = PackReader::new(&paths);
        for (loc, expected) in locs.iter().zip(bodies.iter()) {
            assert_eq!(&r.read(*loc).unwrap(), expected);
        }
        std::fs::remove_dir_all(&dir).ok();
    }
}
