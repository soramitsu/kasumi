// Shim for `mod common` of word_order.rs: the test uses only Dir. The kamotsu crate is not built for each mutant.
use std::path::{Path, PathBuf};
pub struct Dir(PathBuf);
impl Dir {
    pub fn new(name: &str) -> Dir { let p = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("wo-{}-{name}", std::process::id())); let _ = std::fs::remove_dir_all(&p); std::fs::create_dir_all(&p).unwrap(); Dir(p) }
    pub fn path(&self) -> &Path { &self.0 }
}
impl Drop for Dir { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
