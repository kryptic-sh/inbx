//! Where an account's inbx-managed keys are.

use std::path::{
    Path,
    PathBuf,
};

/// The key directories of an account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyDirs {
    /// Where keys are written. A key file that is in both directories is read
    /// from here, while the list of keys names those of `shared` first.
    pub own: PathBuf,
    /// The directory the accounts shared up to 0.8.0, which is still read.
    pub shared: Option<PathBuf>,
}

impl KeyDirs {
    /// `dir` for everything, as `pgp.managed_dir` sets it.
    pub fn only(dir: PathBuf) -> Self {
        Self {
            own: dir,
            shared: None,
        }
    }

    /// The directories in the order they are searched.
    pub fn iter(&self) -> impl Iterator<Item = &Path> {
        std::iter::once(self.own.as_path()).chain(self.shared.as_deref())
    }
}
