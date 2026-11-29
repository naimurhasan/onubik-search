use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Paths {
    pub root: PathBuf,
}

impl Paths {
    pub fn new(root: impl AsRef<Path>) -> Self {
        Self {
            root: root.as_ref().to_path_buf(),
        }
    }

    pub fn catalog(&self) -> PathBuf {
        self.root.join("catalog.sqlite")
    }

    pub fn packs(&self) -> PathBuf {
        self.root.join("packs")
    }

    pub fn pack_file(&self, pack_id: u32) -> PathBuf {
        self.packs().join(format!("pack-{pack_id:06}.bin"))
    }

    pub fn index_root(&self) -> PathBuf {
        self.root.join("index")
    }

    pub fn generation(&self, gen: u32) -> PathBuf {
        self.index_root().join(format!("gen-{gen:06}"))
    }

    pub fn fst(&self, gen: u32) -> PathBuf {
        self.root.join("fst").join(format!("gen-{gen:06}"))
    }

    pub fn current(&self) -> PathBuf {
        self.root.join("CURRENT")
    }

    pub fn downloads(&self) -> PathBuf {
        self.root.join("downloads")
    }

    pub fn ensure(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(self.packs())?;
        std::fs::create_dir_all(self.index_root())?;
        std::fs::create_dir_all(self.root.join("fst"))?;
        std::fs::create_dir_all(self.downloads())?;
        Ok(())
    }

    pub fn read_current(&self) -> Option<u32> {
        let raw = std::fs::read_to_string(self.current()).ok()?;
        raw.trim().strip_prefix("gen-")?.parse().ok()
    }

    pub fn write_current(&self, gen: u32) -> std::io::Result<()> {
        let tmp = self.root.join("CURRENT.tmp");
        std::fs::write(&tmp, format!("gen-{gen:06}\n"))?;
        std::fs::rename(tmp, self.current())
    }
}
