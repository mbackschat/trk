//! Whether an installation has put another trk where this one was started from.
use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};

/// The file, and how it looked at the start.
pub struct Program {
    path: PathBuf,
    began: Option<(SystemTime, u64)>,
}

impl Program {
    /// This one. Without a path nothing is ever noticed, and nothing else depends on it.
    pub fn own() -> Self {
        Self::at(std::env::current_exe().unwrap_or_default())
    }

    fn at(path: PathBuf) -> Self {
        let began = Self::look(&path);
        Self { path, began }
    }

    fn look(path: &Path) -> Option<(SystemTime, u64)> {
        let file = std::fs::metadata(path).ok()?;
        Some((file.modified().ok()?, file.len()))
    }

    /// Not while there is none, which is so for a moment of an installation.
    pub fn is_replaced(&self) -> bool {
        self.began.zip(Self::look(&self.path)).is_some_and(|(began, now)| began != now)
    }
}

#[cfg(test)]
mod tests {
    use super::Program;

    /// UI-65
    #[test]
    fn ui_65_another_program_in_the_same_place_is_noticed() {
        let folder = std::env::temp_dir().join(format!("trk-program-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("trk");
        std::fs::write(&path, "one").unwrap();
        let program = Program::at(path.clone());
        let same = program.is_replaced();
        std::fs::remove_file(&path).unwrap();
        let gone = program.is_replaced();
        std::fs::write(&path, "another").unwrap();
        let other = program.is_replaced();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!((same, gone, other), (false, false, true));
    }
}
