//! All database names are relative to the locked directory fd: exclusively
//! for the writer, shared for read-only handles. Each generation file also
//! carries the database incarnation in its name.
use crate::{
    BlockCodec, invalid,
    live_wal::{Reach, note_sync, sync_to},
};
use rustix::fs::{self, AtFlags, Dir, Mode, OFlags};
use std::os::unix::fs::MetadataExt;
use std::{
    collections::BTreeSet,
    ffi::{OsStr, OsString},
    fs::File,
    io::{self, ErrorKind, Read, Write},
    path::{Path, PathBuf},
};
use uuid::Uuid;

pub(super) const MANIFEST: &str = "MANIFEST";
const CREATE_PREFIX: &str = ".kasumi-init-v1-";
const CREATE_BUDGET_PREFIX: &str = ".kasumi-init-v3-";
const CREATE_ZSTD_PREFIX: &str = ".kasumi-init-v4-";

/// What a creation fixes before its manifest exists, so that an interrupted
/// one resumes as the same database. The first bootstraps recorded no budget;
/// those are always LZ4.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Shape {
    pub budget: Option<u64>,
    pub codec: BlockCodec,
}
pub(super) type Bootstrap = ([u8; 16], Shape);

#[cfg(test)]
std::thread_local! {
    /// Make this thread's next file removal fail, as a device error would.
    pub(crate) static FAIL_NEXT_REMOVE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Make this thread's next manifest publication fail after its rename,
    /// before the directory synchronization that would make it durable.
    pub(crate) static FAIL_AFTER_RENAME: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(super) struct Files {
    directory: File,
}
impl Files {
    /// The parent directory and final name of a database path. A path with no
    /// final name of its own, such as `..`, is resolved first.
    fn locate(path: &Path) -> io::Result<(PathBuf, OsString)> {
        let full = std::path::absolute(path)?;
        let full = if full.file_name().is_none() {
            full.canonicalize()?
        } else {
            full
        };
        let name = full.file_name().ok_or_else(|| {
            io::Error::new(
                ErrorKind::InvalidInput,
                "database cannot be the filesystem root",
            )
        })?;
        let parent = full
            .parent()
            .ok_or_else(|| invalid("missing live parent"))?;
        Ok((parent.to_owned(), name.to_owned()))
    }

    pub(super) fn lock(path: &Path, create: bool) -> io::Result<(Self, u64)> {
        let (parent, name) = Self::locate(path)?;
        let parent = File::open(parent)?;
        if create {
            match fs::mkdirat(&parent, &name, Mode::from_raw_mode(0o700)) {
                Ok(()) | Err(rustix::io::Errno::EXIST) => {}
                Err(e) => return Err(e.into()),
            }
        }
        let directory = File::from(fs::openat(
            &parent,
            &name,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )?);
        directory.try_lock()?;
        if create {
            note_sync();
            parent.sync_all()?;
        }
        Ok((Self { directory }, u64::from(create)))
    }

    /// Open an existing database for a reader that changes nothing. Nothing is
    /// created: the lock is an advisory `flock` on the directory's own
    /// read-only descriptor, shared between readers. A writer holds that lock
    /// exclusively, so a reader is refused while a writer is open and a
    /// writer is refused while any reader is. The directory is opened by its
    /// path, which needs search permission on the directories above it but
    /// not read permission on its parent.
    pub(super) fn lock_shared(path: &Path) -> io::Result<Self> {
        let (parent, name) = Self::locate(path)?;
        // Joining the name drops a trailing separator, which would otherwise
        // let a final symlink be followed.
        let directory = File::from(fs::open(
            parent.join(name),
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )?);
        match directory.try_lock_shared() {
            Ok(()) => Ok(Self { directory }),
            Err(std::fs::TryLockError::WouldBlock) => Err(io::Error::new(
                ErrorKind::WouldBlock,
                "live database is open for writing",
            )),
            Err(std::fs::TryLockError::Error(e)) => Err(e),
        }
    }

    pub(super) fn sync(&self, count: &mut u64) -> io::Result<()> {
        note_sync();
        self.directory.sync_all()?;
        *count = count.saturating_add(1);
        Ok(())
    }

    /// Synchronize the directory to `reach`.
    pub(super) fn sync_to(&self, count: &mut u64, reach: Reach) -> io::Result<()> {
        sync_to(&self.directory, reach)?;
        *count = count.saturating_add(1);
        Ok(())
    }

    fn names(&self, mut visit: impl FnMut(&str) -> io::Result<()>) -> io::Result<()> {
        let entries = Dir::read_from(&self.directory)?;
        for entry in entries {
            let entry = entry?;
            let name = entry
                .file_name()
                .to_str()
                .map_err(|_| invalid("non-UTF8 live database entry"))?;
            if name != "." && name != ".." {
                visit(name)?;
            }
        }
        Ok(())
    }

    /// The marker is an atomic name containing a fresh, syntactically valid
    /// incarnation. Ordinary filenames never authorize destructive bootstrap.
    pub(super) fn creation_marker(&self, create: Option<Shape>) -> io::Result<Option<Bootstrap>> {
        let mut count = 0;
        let mut marker = None;
        self.names(|name| {
            count += 1;
            let budgeted = [
                (CREATE_ZSTD_PREFIX, BlockCodec::Zstd),
                (CREATE_BUDGET_PREFIX, BlockCodec::Lz4),
            ]
            .into_iter()
            .find_map(|(prefix, codec)| Some((name.strip_prefix(prefix)?, codec)));
            let candidate = if let Some((rest, codec)) = budgeted {
                let (hex, uuid) = rest
                    .split_once('-')
                    .ok_or_else(|| invalid("invalid bootstrap budget"))?;
                let n = u64::from_str_radix(hex, 16)
                    .map_err(|_| invalid("invalid bootstrap budget"))?;
                if !crate::live::valid_budget(n) || hex != format!("{n:x}") {
                    return Err(invalid("invalid bootstrap budget"));
                }
                let budget = Some(n);
                Some((uuid, Shape { budget, codec }))
            } else {
                name.strip_prefix(CREATE_PREFIX).map(|id| {
                    let (budget, codec) = (None, BlockCodec::Lz4);
                    (id, Shape { budget, codec })
                })
            };
            if let Some((suffix, shape)) = candidate {
                let id = Uuid::parse_str(suffix)
                    .map_err(|_| invalid("invalid live bootstrap identity"))?;
                if suffix != id.simple().to_string()
                    || id.get_version_num() != 4
                    || marker.replace((*id.as_bytes(), shape)).is_some()
                {
                    return Err(invalid("invalid live bootstrap marker"));
                }
                // NOFOLLOW and DIRECTORY refuse symlinks and foreign file types.
                let marker = fs::openat(
                    &self.directory,
                    name,
                    OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW,
                    Mode::empty(),
                )?;
                for entry in Dir::read_from(marker)? {
                    if !matches!(entry?.file_name().to_bytes(), b"." | b"..") {
                        return Err(invalid("nonempty live creation marker"));
                    }
                }
            }
            Ok(())
        })?;
        if let (None, Some(shape)) = (marker, create) {
            if count != 0 {
                return Err(io::Error::new(
                    ErrorKind::AlreadyExists,
                    "live database requires an empty directory",
                ));
            }
            let id = Uuid::new_v4();
            fs::mkdirat(
                &self.directory,
                Self::marker(id.as_bytes(), shape),
                Mode::from_raw_mode(0o700),
            )?;
            marker = Some((*id.as_bytes(), shape));
        }
        Ok(marker)
    }

    fn marker(id: &[u8; 16], shape: Shape) -> String {
        let uid = Uuid::from_bytes(*id).simple();
        match (shape.budget, shape.codec) {
            (Some(n), BlockCodec::Zstd) => format!("{CREATE_ZSTD_PREFIX}{n:x}-{uid}"),
            (Some(n), BlockCodec::Lz4) => format!("{CREATE_BUDGET_PREFIX}{n:x}-{uid}"),
            (None, _) => format!("{CREATE_PREFIX}{uid}"),
        }
    }
    pub(super) fn remove_marker(&self, id: &[u8; 16], shape: Shape) -> io::Result<bool> {
        match fs::unlinkat(&self.directory, Self::marker(id, shape), AtFlags::REMOVEDIR) {
            Ok(()) => Ok(true),
            Err(rustix::io::Errno::NOENT) => Ok(false),
            Err(e) => Err(e.into()),
        }
    }
    pub(super) fn name(id: &[u8; 16], suffix: &str) -> String {
        format!(".kasumi-{}-{suffix}", Uuid::from_bytes(*id).simple())
    }
    pub(super) fn read(&self, name: &str) -> io::Result<File> {
        self.open(name, OFlags::RDONLY)
    }
    pub(super) fn writable(&self, name: &str) -> io::Result<File> {
        let file = self.open(name, OFlags::RDWR)?;
        file.try_lock()?;
        Ok(file)
    }
    pub(super) fn fresh(&self, name: &str) -> io::Result<File> {
        self.open(name, OFlags::RDWR | OFlags::CREATE | OFlags::EXCL)
    }
    fn open(&self, name: &str, flags: OFlags) -> io::Result<File> {
        debug_assert!(!name.as_bytes().contains(&b'/'));
        let file = File::from(fs::openat(
            &self.directory,
            OsStr::new(name),
            flags | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::from_raw_mode(0o600),
        )?);
        let meta = file.metadata()?;
        if !meta.is_file() || meta.nlink() != 1 {
            return Err(invalid("live database requires private regular files"));
        }
        Ok(file)
    }
    /// Replace the manifest. Its new contents and the directory, with every
    /// file created since the last synchronization, reach `barrier` before
    /// the rename, and the rename reaches it before this returns. Files
    /// written before were handed to the device: a durable barrier flushes
    /// them with the device cache, and an ordered one keeps them before the
    /// rename.
    pub(super) fn publish(
        &self,
        id: &[u8; 16],
        bytes: &[u8],
        syncs: &mut u64,
        barrier: Reach,
    ) -> io::Result<()> {
        let temp = Self::name(id, "head-next");
        let mut file = self.fresh(&temp)?;
        file.write_all(bytes)?;
        sync_to(&file, Reach::Handed)?;
        self.sync_to(syncs, barrier)?;
        fs::renameat(&self.directory, temp, &self.directory, MANIFEST)?;
        #[cfg(test)]
        if FAIL_AFTER_RENAME.take() {
            return Err(io::Error::from_raw_os_error(libc::EIO));
        }
        self.sync_to(syncs, barrier)
    }
    pub(super) fn remove(&self, name: &str) -> io::Result<bool> {
        #[cfg(test)]
        if FAIL_NEXT_REMOVE.take() {
            return Err(io::Error::from_raw_os_error(libc::EIO));
        }
        match self.read(name) {
            Ok(_) => {
                fs::unlinkat(&self.directory, name, AtFlags::empty())?;
                Ok(true)
            }
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// A crashed bootstrap can leave only prefixes of this exact empty
    /// incarnation. Validate every file, then remove those private fragments.
    pub(super) fn reset_bootstrap(
        &self,
        id: &[u8; 16],
        shape: Shape,
        expected: &[(&str, &[u8])],
    ) -> io::Result<()> {
        let marker = Self::marker(id, shape);
        self.names(|name| {
            if name == marker {
                return Ok(());
            }
            let (_, bytes) = expected
                .iter()
                .find(|(known, _)| name == *known)
                .ok_or_else(|| invalid("foreign file in live bootstrap"))?;
            let mut file = self.read(name)?;
            let len = file.metadata()?.len();
            if len > bytes.len() as u64 {
                return Err(invalid("foreign data in live bootstrap"));
            }
            let mut found = vec![0; len as usize];
            file.read_exact(&mut found)?;
            if found != bytes[..found.len()] {
                return Err(invalid("invalid live bootstrap prefix"));
            }
            Ok(())
        })?;
        for (name, _) in expected {
            self.remove(name)?;
        }
        Ok(())
    }

    /// Sweep only canonical engine allocation names for this UUID. Caller
    /// first synchronizes the selected manifest and all of its active names.
    pub(super) fn reclaim(&self, id: &[u8; 16], keep: &BTreeSet<String>) -> io::Result<bool> {
        let prefix = Self::name(id, "");
        let mut obsolete = Vec::new();
        self.names(|name| {
            if keep.contains(name) {
                return Ok(());
            }
            let Some(suffix) = name.strip_prefix(&prefix) else {
                return Ok(());
            };
            let numeric = |s: &str| s.parse::<u64>().ok().is_some_and(|n| n.to_string() == s);
            let known = suffix == "head-next"
                || suffix.strip_prefix("wal-").is_some_and(|ids| {
                    ids.split_once('-')
                        .is_some_and(|(seq, tier)| numeric(seq) && numeric(tier))
                })
                || suffix.strip_prefix("run-").is_some_and(|ids| {
                    ids.split_once('-')
                        .is_some_and(|(seq, part)| numeric(seq) && numeric(part))
                });
            if known {
                if obsolete.len() >= 2 * 64 + 8 {
                    return Err(invalid("too many unselected live generations"));
                }
                obsolete.push(name.to_owned());
            }
            Ok(())
        })?;
        let changed = !obsolete.is_empty();
        for name in obsolete {
            self.remove(&name)?;
        }
        Ok(changed)
    }
}
