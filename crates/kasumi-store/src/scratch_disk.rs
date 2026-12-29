//! Shared admission for encrypted temporary storage, independent of deterministic
//! tenant quotas. Charges follow the actual file owner, including detached workers
//! and immutable snapshot readers. This does not reserve persistent database space
//! or make filesystem allocation immune to other processes or device failures.
use crate::DiskOpenError;
use crate::{
    ReserveError,
    capacity_refusal::{
        CapacityCheck, CapacityRefusal, CapacityRefusalCount, RefusalLedger, floor_headroom,
    },
    device_disk::{DeviceDisk, DeviceSelection},
    disk_memory::{self, DiskMemoryRequirements, Lease, List, NodeDiskMemoryAdmission},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    ffi::CString,
    fs::File,
    io,
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    path::PathBuf,
    sync::{Arc, Mutex},
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScratchDiskConfig {
    pub directory: PathBuf,
    /// Aggregate physical allocation capacity, including each live file allowance.
    pub max_bytes: u64,
    /// Per-file physical allocation overhead, admitted before file creation
    /// and retained independently of the exact ciphertext EOF reservation.
    pub file_allocation_policy: crate::FileAllocationPolicy,
    /// Leave this observed filesystem capacity outside scratch admission so
    /// permanent journal, archive publication and operator recovery can progress.
    pub min_free_bytes: u64,
    /// Per-table native page/value cache ceiling, including cache metadata and
    /// retained versions. Every allocation also uses this disk's shared
    /// installed memory provider. Zero explicitly disables retention.
    pub native_cache_bytes: u64,
}
impl ScratchDiskConfig {
    pub fn validate(&self) -> Result<()> {
        self.file_allocation_policy.validate()?;
        ensure!(
            self.directory.is_absolute(),
            "scratch directory must be absolute"
        );
        ensure!(
            self.max_bytes > 0 && self.max_bytes <= i64::MAX as u64,
            "scratch byte budget is zero or exceeds supported file offsets"
        );
        ensure!(
            self.max_bytes.checked_add(self.min_free_bytes).is_some(),
            "scratch capacity and filesystem reserve overflow"
        );
        ensure!(
            self.native_cache_bytes <= usize::MAX as u64,
            "scratch native cache exceeds supported address space"
        );
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ScratchDiskSnapshot {
    pub max_bytes: u64,
    pub min_free_bytes: u64,
    pub native_cache_bytes: u64,
    pub charged_bytes: u64,
    pub live_files: u64,
    /// Capacity promised but not yet observed in allocated file blocks, shared
    /// with every scratch governor on the same physical filesystem in this process.
    pub filesystem_pending_bytes: u64,
    /// The floor the scratch checks keep free: the largest `min_free_bytes`
    /// of any owner registered on this filesystem in this process.
    pub filesystem_min_free_bytes: u64,
    pub filesystem_available_bytes: Option<u64>,
    /// The margin the scratch floor check compares each request with, from
    /// the same locked sample: available less pending less the floor.
    pub filesystem_headroom_bytes: Option<i64>,
    pub filesystem_total_bytes: Option<u64>,
    pub filesystem_used_bytes: Option<u64>,
    pub filesystem_admission_ready: bool,
    /// Refusals of each scratch capacity check since this owner opened.
    pub capacity_refusals: [CapacityRefusalCount; 3],
    /// The most recent refusal, with the figures its check compared.
    pub last_capacity_refusal: Option<CapacityRefusal>,
}
#[derive(Default, Debug)]
struct State {
    bytes: u64,
    files: u64,
    reserved_files: u64,
    refusals: RefusalLedger<3>,
}
struct RegisteredScratch {
    identity: (u64, u64),
    owner: Arc<ScratchDisk>,
    // Installed ownership, like NodeDisk: this entry and its actual owner remain
    // funded together until process exit, including external Weak observers.
    _charge: Lease,
}
type Registry = parking_lot::Mutex<List<RegisteredScratch>>;
fn registry() -> &'static Registry {
    static REGISTRY: Registry = parking_lot::Mutex::new(List::new());
    &REGISTRY
}

pub struct ScratchDisk {
    config: ScratchDiskConfig,
    memory: Arc<dyn NodeDiskMemoryAdmission>,
    directory_c: CString,
    identity: (u64, u64),
    directory: File,
    allocation_unit: u64,
    state: Mutex<State>,
    device: DeviceDisk,
    #[cfg(test)]
    available_override: Mutex<Option<u64>>,
    #[cfg(test)]
    after_file_open_error: Mutex<Option<io::Error>>,
    #[cfg(test)]
    synchronizations: std::sync::atomic::AtomicU64,
    _memory_charge: Lease,
}
impl std::fmt::Debug for ScratchDisk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScratchDisk")
            .field("config", &self.config)
            .field("snapshot", &self.snapshot())
            .finish_non_exhaustive()
    }
}
impl ScratchDisk {
    /// Open one exact private directory. Another live owner of the same physical
    /// directory shares the original governor and must request identical budgets.
    /// Parents must already exist; no implicit system temporary-directory fallback.
    pub fn memory(&self) -> &Arc<dyn NodeDiskMemoryAdmission> {
        &self.memory
    }
    /// The explicit configured share passed to each encrypted scratch table.
    /// Concurrent tables remain bounded by the same installed memory provider.
    pub fn native_cache_config(&self) -> kasumi_kv::CacheConfig {
        kasumi_kv::CacheConfig {
            byte_limit: self.config.native_cache_bytes,
        }
    }
    pub fn required_metadata_bytes(config: &ScratchDiskConfig) -> Result<u64> {
        use std::os::unix::ffi::OsStrExt;
        config.validate()?;
        let path = u64::try_from(config.directory.as_os_str().as_bytes().len())?;
        Ok(disk_memory::add(
            disk_memory::arc::<Self>()?,
            disk_memory::add(64 << 10, disk_memory::mul(3, disk_memory::add(path, 1)?)?)?,
        )?)
    }
    pub fn memory_requirements(config: &ScratchDiskConfig) -> Result<DiskMemoryRequirements> {
        let (device_bytes, registration_bytes) = DeviceDisk::metadata_requirements()?;
        let registry_bytes = disk_memory::allocation::<disk_memory::Entry<RegisteredScratch>>(1)?;
        Ok(DiskMemoryRequirements {
            owner_bytes: Self::required_metadata_bytes(config)?,
            registry_bytes,
            device_bytes,
            registration_bytes,
        })
    }
    pub fn open(
        config: &ScratchDiskConfig,
        memory: Arc<dyn NodeDiskMemoryAdmission>,
    ) -> std::result::Result<Arc<Self>, DiskOpenError> {
        Self::open_inner(config, memory, DeviceSelection::Installed)
    }
    #[cfg(any(test, feature = "test-utils"))]
    pub fn open_fixture(
        config: &ScratchDiskConfig,
        memory: Arc<dyn NodeDiskMemoryAdmission>,
    ) -> std::result::Result<Arc<Self>, DiskOpenError> {
        Self::open_inner(config, memory, DeviceSelection::Isolated)
    }
    fn open_inner(
        config: &ScratchDiskConfig,
        memory: Arc<dyn NodeDiskMemoryAdmission>,
        selection: DeviceSelection,
    ) -> std::result::Result<Arc<Self>, DiskOpenError> {
        use std::os::unix::ffi::OsStrExt;
        config.validate()?;
        let mut registry = registry().try_lock().ok_or(DiskOpenError::RegistryBusy)?;
        let existing = registry
            .find(|entry| entry.owner.config.directory == config.directory)
            .map(|entry| entry.owner.clone());
        if let Some(existing) = existing {
            disk_memory::require(
                existing.config == *config,
                "live scratch directory has different installed budgets or path",
            )?;
            disk_memory::require(
                Arc::ptr_eq(existing.memory(), &memory),
                "live scratch directory has different memory admission",
            )?;
            existing.verify_nonallocating()?;
            return Ok(existing);
        }
        let requirements = Self::memory_requirements(config)?;
        let charge = memory.clone().reserve_installed(requirements.owner_bytes)?;
        let registry_charge = memory
            .clone()
            .reserve_installed(requirements.registry_bytes)?;
        let directory_c =
            CString::new(config.directory.as_os_str().as_bytes()).map_err(anyhow::Error::from)?;
        match crate::private_files::create_directory(&config.directory) {
            Ok(()) => {}
            Err(error)
                if error
                    .downcast_ref::<io::Error>()
                    .is_some_and(|e| e.kind() == io::ErrorKind::AlreadyExists) => {}
            Err(error) => return Err(error.context("creating scratch directory").into()),
        }
        let directory = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(&config.directory)
            .context("opening private scratch directory")?;
        let metadata = directory.metadata()?;
        check_directory(&metadata)?;
        let identity = (metadata.dev(), metadata.ino());
        disk_memory::require(
            !registry.iter().any(|entry| entry.identity == identity),
            "scratch physical directory already has another installed path",
        )?;
        let (_, allocation_unit) = filesystem(&directory)?;
        let device = selection.open(metadata.dev(), config.min_free_bytes, memory.clone())?;
        let disk = Arc::new(Self {
            config: config.clone(),
            memory,
            directory_c,
            identity,
            directory,
            allocation_unit,
            device,
            state: Mutex::new(State::default()),
            #[cfg(test)]
            available_override: Mutex::new(None),
            #[cfg(test)]
            after_file_open_error: Mutex::new(None),
            #[cfg(test)]
            synchronizations: std::sync::atomic::AtomicU64::new(0),
            _memory_charge: charge,
        });
        drop(disk.state.lock().expect("unpublished scratch state"));
        #[cfg(test)]
        drop(disk.available_override.lock().unwrap());
        let entry = List::prepare(RegisteredScratch {
            identity,
            owner: disk.clone(),
            _charge: registry_charge,
        });
        registry.insert(entry);
        Ok(disk)
    }
    fn verify_nonallocating(&self) -> io::Result<()> {
        let fd = unsafe {
            libc::open(
                self.directory_c.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let observed = unsafe { File::from_raw_fd(fd) };
        let metadata = observed.metadata()?;
        let retained = self.directory.metadata()?;
        if !metadata.is_dir()
            || metadata.uid() != unsafe { libc::geteuid() }
            || metadata.mode() & 0o077 != 0
            || (metadata.dev(), metadata.ino()) != self.identity
            || (retained.dev(), retained.ino()) != self.identity
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(())
    }
    /// Trusted fixture setup must retain the enclosing private directory for
    /// the full fixture scope. The installed owner never owns a TempDir cleanup.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn fixture(
        directory: impl AsRef<std::path::Path>,
        memory: Arc<dyn NodeDiskMemoryAdmission>,
    ) -> Arc<Self> {
        let config = ScratchDiskConfig {
            directory: directory.as_ref().to_owned(),
            max_bytes: 256 << 30,
            min_free_bytes: 0,
            // General-purpose fixture files may occupy extent metadata above rounded EOF.
            file_allocation_policy: crate::FileAllocationPolicy::fixture(),
            native_cache_bytes: 8 << 20,
        };
        crate::test_utils::retry_disk_registry(|| Self::open_fixture(&config, memory.clone()))
            .expect("fixture scratch governor")
    }
    #[cfg(any(test, feature = "test-utils"))]
    pub fn isolated_fixture(
        directory: impl AsRef<std::path::Path>,
        max_bytes: u64,
        memory: Arc<dyn NodeDiskMemoryAdmission>,
    ) -> Arc<Self> {
        let config = ScratchDiskConfig {
            directory: directory.as_ref().to_owned(),
            max_bytes,
            min_free_bytes: 0,
            file_allocation_policy: crate::FileAllocationPolicy::new(0).unwrap(),
            native_cache_bytes: 8 << 20,
        };
        crate::test_utils::retry_disk_registry(|| Self::open_fixture(&config, memory.clone()))
            .expect("isolated scratch governor")
    }
    #[cfg(test)]
    pub(crate) fn test_with_device(
        directory: PathBuf,
        device: DeviceDisk,
        available: u64,
    ) -> Arc<Self> {
        let memory = device.memory().clone();
        let config = ScratchDiskConfig {
            directory,
            max_bytes: 16 << 20,
            min_free_bytes: 0,
            file_allocation_policy: crate::FileAllocationPolicy::new(0).unwrap(),
            native_cache_bytes: 8 << 20,
        };
        // Each rejected fixture attempt drops an unused registration on this
        // same device. Only typed registry contention is retried; the installed
        // constructors still return immediately without waiting or reopening.
        let owner = crate::test_utils::retry_disk_registry(|| {
            Self::open_inner(
                &config,
                memory.clone(),
                DeviceSelection::Existing(device.share(0)),
            )
        })
        .unwrap();
        *owner.available_override.lock().unwrap() = Some(available);
        owner
    }
    pub fn snapshot(&self) -> ScratchDiskSnapshot {
        let state = self.lock_state();
        let pending = self.device.lock();
        let physical = filesystem_usage(&self.directory).ok();
        let available = self.available().ok();
        let min_free = pending.minimum_free_bytes();
        ScratchDiskSnapshot {
            max_bytes: self.config.max_bytes,
            min_free_bytes: self.config.min_free_bytes,
            native_cache_bytes: self.config.native_cache_bytes,
            charged_bytes: state.bytes,
            live_files: state.files,
            filesystem_pending_bytes: *pending,
            filesystem_min_free_bytes: min_free,
            filesystem_available_bytes: available,
            filesystem_headroom_bytes: available.map(|available| {
                let headroom = floor_headroom(available, *pending, min_free);
                i64::try_from(headroom).unwrap_or(if headroom < 0 { i64::MIN } else { i64::MAX })
            }),
            filesystem_total_bytes: physical.map(|(total, _)| total),
            filesystem_used_bytes: physical.map(|(_, used)| used),
            filesystem_admission_ready: pending.admission_ready(),
            capacity_refusals: state.refusals.counts(CapacityCheck::SCRATCH),
            last_capacity_refusal: state.refusals.last(),
        }
    }
    /// Count and keep one refusal under the caller's State guard.
    fn refused(state: &mut State, refusal: CapacityRefusal) -> ReserveError {
        ReserveError::Capacity(state.refusals.record(refusal))
    }
    /// The scratch floor check shared by file creation, growth and claims.
    /// Passing it bounds `pending + bytes` by the available sample.
    fn floor_refusal(
        bytes: u64,
        pending: u64,
        min_free: u64,
        available: u64,
    ) -> Option<CapacityRefusal> {
        (i128::from(bytes) > floor_headroom(available, pending, min_free)).then_some(
            CapacityRefusal {
                check: CapacityCheck::ScratchFilesystemFloor,
                requested: bytes,
                in_use: pending,
                limit: available,
                min_free,
                filesystem: None,
            },
        )
    }
    /// Fully synchronize an anonymous extent of this governor. Only extent
    /// settlement needs this, and only when the filesystem over-reports the
    /// extent's allocation before it (see `Charge::shrink`).
    fn synchronized(&self, file: &File) -> io::Result<()> {
        crate::sync_trace::site(crate::sync_trace::Site::Scratch, || {
            crate::sync_trace::sync(|| file.sync_all())
        })?;
        #[cfg(test)]
        self.synchronizations
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }
    /// Successful full synchronization requests issued through this governor.
    #[cfg(test)]
    pub(crate) fn physical_synchronizations(&self) -> u64 {
        self.synchronizations
            .load(std::sync::atomic::Ordering::Relaxed)
    }
    fn lock_state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| {
            self.device.lock().fail_owner();
            p.into_inner()
        })
    }
    fn available(&self) -> io::Result<u64> {
        #[cfg(test)]
        if let Some(available) = *self.available_override.lock().unwrap() {
            return Ok(available);
        }
        filesystem(&self.directory).map(|v| v.0)
    }
    /// Extent arithmetic past `u64` cannot be charged; it is not a capacity check.
    fn rounded(&self, ciphertext_len: u64) -> io::Result<u64> {
        ciphertext_len
            .div_ceil(self.allocation_unit)
            .checked_mul(self.allocation_unit)
            .ok_or_else(|| io::ErrorKind::StorageFull.into())
    }
    pub(crate) fn file_ceiling(&self, ciphertext_len: u64) -> io::Result<u64> {
        self.rounded(ciphertext_len)?
            .checked_add(
                self.rounded(
                    self.config
                        .file_allocation_policy
                        .maximum_extra_extent_bytes,
                )?,
            )
            .ok_or_else(|| io::ErrorKind::StorageFull.into())
    }
    pub(crate) fn file(self: &Arc<Self>) -> io::Result<(File, Charge)> {
        let mut charge = {
            let bytes = self.file_ceiling(0)?;
            let mut state = self.lock_state();
            let mut pending = self.device.lock();
            if !pending.admission_ready() {
                return Err(io::ErrorKind::Other.into());
            }
            let Some(next) = state
                .bytes
                .checked_add(bytes)
                .filter(|next| *next <= self.config.max_bytes)
            else {
                let refusal = CapacityRefusal {
                    check: CapacityCheck::ScratchExtent,
                    requested: bytes,
                    in_use: state.bytes,
                    limit: self.config.max_bytes,
                    min_free: 0,
                    filesystem: None,
                };
                return Err(Self::refused(&mut state, refusal).into());
            };
            let Some(files) = state
                .files
                .checked_add(1)
                .filter(|files| files.checked_add(state.reserved_files).is_some())
            else {
                let refusal = CapacityRefusal {
                    check: CapacityCheck::ScratchFiles,
                    requested: 1,
                    in_use: state.files.saturating_add(state.reserved_files),
                    limit: u64::MAX,
                    min_free: 0,
                    filesystem: None,
                };
                return Err(Self::refused(&mut state, refusal).into());
            };
            let available = self.available().inspect_err(|_| pending.fail_owner())?;
            let floor =
                Self::floor_refusal(bytes, *pending, pending.minimum_free_bytes(), available);
            let promised = pending.checked_add(bytes);
            let (None, Some(promised)) = (floor, promised) else {
                let refusal = floor.unwrap_or(CapacityRefusal {
                    check: CapacityCheck::ScratchFilesystemFloor,
                    requested: bytes,
                    in_use: *pending,
                    limit: available,
                    min_free: pending.minimum_free_bytes(),
                    filesystem: None,
                });
                return Err(Self::refused(&mut state, refusal).into());
            };
            pending.set_pending(promised)?;
            state.bytes = next;
            state.files = files;
            Charge {
                disk: self.clone(),
                identity: (0, 0),
                bytes,
                allocated: 0,
                reserved_len: 0,
                release_on_drop: true,
            }
        };
        check_directory(&self.directory.metadata()?).map_err(io::Error::other)?;
        let name = CString::new(format!("kasumi-scratch-{}", uuid::Uuid::new_v4())).unwrap();
        // The opened directory descriptor, not a replaceable pathname, selects
        // the filesystem. The random name is removed before any payload is written.
        let descriptor = unsafe {
            libc::openat(
                self.directory.as_raw_fd(),
                name.as_ptr(),
                libc::O_RDWR | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                0o600,
            )
        };
        if descriptor < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: successful openat returned a new owned descriptor.
        let file = unsafe { File::from_raw_fd(descriptor) };
        // Acquired failures cannot prove unlink and native close retirement.
        // Keep the admitted allowance and fence further allocation on that path.
        charge.release_on_drop = false;
        #[cfg(test)]
        if let Some(error) = self.after_file_open_error.lock().unwrap().take() {
            return Err(error);
        }
        if unsafe { libc::unlinkat(self.directory.as_raw_fd(), name.as_ptr(), 0) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let metadata = file.metadata()?;
        if !metadata.is_file()
            || metadata.nlink() != 0
            || metadata.mode() & 0o077 != 0
            || metadata.uid() != unsafe { libc::geteuid() }
        {
            return Err(io::Error::from(io::ErrorKind::InvalidData));
        }
        charge.identity = (metadata.dev(), metadata.ino());
        charge.observe(&file)?;
        charge.release_on_drop = true;
        Ok((file, charge))
    }
}

fn check_directory(metadata: &std::fs::Metadata) -> Result<()> {
    ensure!(
        metadata.is_dir()
            && metadata.mode() & 0o077 == 0
            && metadata.uid() == unsafe { libc::geteuid() },
        "scratch directory must be private and owned"
    );
    Ok(())
}

fn filesystem_stat(directory: &File) -> io::Result<libc::statvfs> {
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: stat points to initialized storage and the directory remains open.
    if unsafe { libc::fstatvfs(directory.as_raw_fd(), &mut stat) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(stat)
}

fn filesystem_usage(directory: &File) -> io::Result<(u64, u64)> {
    let stat = filesystem_stat(directory)?;
    let unit = stat.f_frsize as u64;
    let blocks = stat.f_blocks as u64;
    let free = stat.f_bfree as u64;
    if unit == 0 || blocks == 0 {
        return Err(io::Error::from(io::ErrorKind::InvalidData));
    }
    let total = blocks
        .checked_mul(unit)
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))?;
    let used = blocks
        .checked_sub(free)
        .and_then(|used| used.checked_mul(unit))
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))?;
    Ok((total, used))
}

fn filesystem(directory: &File) -> io::Result<(u64, u64)> {
    let stat = filesystem_stat(directory)?;
    let unit = stat.f_frsize as u64;
    if unit == 0 {
        return Err(io::Error::from(io::ErrorKind::Other));
    }
    let available = (stat.f_bavail as u64)
        .checked_mul(unit)
        .ok_or_else(|| io::Error::from(io::ErrorKind::Other))?;
    Ok((available, unit))
}

/// File must close before this guard drops. A failed write keeps the full charge
/// until retry, explicit successful truncation, or final file-owner destruction.
pub(crate) struct Charge {
    disk: Arc<ScratchDisk>,
    identity: (u64, u64),
    bytes: u64,
    allocated: u64,
    reserved_len: u64,
    release_on_drop: bool,
}
impl Charge {
    pub(crate) fn disk(&self) -> &Arc<ScratchDisk> {
        &self.disk
    }
    pub(crate) fn fail_owner(&self) {
        self.disk.device.lock().fail_owner();
    }

    /// A consumed native descriptor with an unobserved result may never return
    /// its file or extent credit, even if the enclosing aggregate is dropped.
    pub(crate) fn native_close_entered(&mut self) {
        self.release_on_drop = false;
    }

    /// Only the observed successful native close restores credit retirement.
    pub(crate) fn native_close_drained(&mut self) {
        self.release_on_drop = true;
    }

    /// Per-operation check: the shared accounting is not poisoned and still
    /// admits work. Locking the retained owner observes a poisoned state
    /// before any physical operation; no pathname or allocated error is needed.
    /// The owned descriptor was verified at creation and cannot change inode,
    /// so its identity is re-verified where allocation is observed, not here.
    pub(crate) fn check_admission(&self) -> io::Result<()> {
        let _state = self.disk.lock_state();
        if !self.disk.device.lock().admission_ready() {
            return Err(io::Error::from(io::ErrorKind::Other));
        }
        Ok(())
    }

    /// The admission check plus one fstat verifying that the descriptor is
    /// still the unlinked, private extent created for this charge. Returns
    /// that observation, so allocation accounting needs no second fstat.
    fn verified_metadata(&self, file: &File) -> io::Result<std::fs::Metadata> {
        self.check_admission()?;
        let metadata = file.metadata().inspect_err(|_| self.fail_owner())?;
        if !metadata.is_file()
            || metadata.nlink() != 0
            || metadata.mode() & 0o077 != 0
            || metadata.uid() != unsafe { libc::geteuid() }
            || (metadata.dev(), metadata.ino()) != self.identity
        {
            self.fail_owner();
            return Err(io::Error::from(io::ErrorKind::InvalidData));
        }
        Ok(metadata)
    }

    /// The ciphertext extent this charge admits; the owner's EOF stays within it.
    pub(crate) fn reserved_len(&self) -> u64 {
        self.reserved_len
    }

    pub(crate) fn grow(&mut self, ciphertext_len: u64) -> io::Result<()> {
        let bytes = self.disk.file_ceiling(ciphertext_len)?;
        let mut state = self.disk.lock_state();
        let mut pending = self.disk.device.lock();
        if !pending.admission_ready() {
            return Err(io::Error::from(io::ErrorKind::Other));
        }
        if bytes <= self.bytes {
            self.reserved_len = self.reserved_len.max(ciphertext_len);
            return Ok(());
        }
        let delta = bytes - self.bytes;
        let Some(next) = state
            .bytes
            .checked_add(delta)
            .filter(|n| *n <= self.disk.config.max_bytes)
        else {
            let refusal = CapacityRefusal {
                check: CapacityCheck::ScratchExtent,
                requested: delta,
                in_use: state.bytes,
                limit: self.disk.config.max_bytes,
                min_free: 0,
                filesystem: None,
            };
            return Err(ScratchDisk::refused(&mut state, refusal).into());
        };
        let available = self
            .disk
            .available()
            .inspect_err(|_| pending.fail_owner())?;
        let min_free = pending.minimum_free_bytes();
        let floor = ScratchDisk::floor_refusal(delta, *pending, min_free, available);
        let (None, Some(promised)) = (floor, pending.checked_add(delta)) else {
            let refusal = floor.unwrap_or(CapacityRefusal {
                check: CapacityCheck::ScratchFilesystemFloor,
                requested: delta,
                in_use: *pending,
                limit: available,
                min_free,
                filesystem: None,
            });
            return Err(ScratchDisk::refused(&mut state, refusal).into());
        };
        pending.set_pending(promised)?;
        state.bytes = next;
        self.bytes = bytes;
        self.reserved_len = self.reserved_len.max(ciphertext_len);
        Ok(())
    }
    pub(crate) fn observe(&mut self, file: &File) -> io::Result<()> {
        let metadata = self.verified_metadata(file)?;
        let allocated = metadata.blocks().checked_mul(512).ok_or_else(|| {
            self.fail_owner();
            io::Error::from(io::ErrorKind::InvalidData)
        })?;
        self.observe_extent(metadata.len(), allocated)
    }
    fn observe_extent(&mut self, ciphertext_len: u64, allocated: u64) -> io::Result<()> {
        if ciphertext_len > self.reserved_len || allocated > self.bytes {
            self.fail_owner();
            return Err(io::Error::from(io::ErrorKind::InvalidData));
        }
        let mut pending = self.disk.device.lock();
        let Some(next) = pending
            .checked_sub(self.bytes - self.allocated)
            .and_then(|n| n.checked_add(self.bytes - allocated))
        else {
            pending.fail_owner();
            return Err(io::Error::from(io::ErrorKind::InvalidData));
        };
        pending.set_pending(next)?;
        self.allocated = allocated;
        Ok(())
    }

    // Settle an anonymous extent at its exact length, returning the unused
    // promises. This also settles a reservation whose capacity was never
    // physically used. An allocation the filesystem has not counted yet keeps
    // its promise until a later observation, so an unsynchronized observation
    // within the paid ceiling settles as is. Only an over-report, such as
    // speculative allocation past EOF, waits for a full synchronization and is
    // observed again; scratch data itself never needs one (`flush_extent`).
    pub(crate) fn shrink(&mut self, file: &File, ciphertext_len: u64) -> io::Result<()> {
        let bytes = self.disk.file_ceiling(ciphertext_len)?;
        let observe = |charge: &Self| {
            let metadata = charge.verified_metadata(file)?;
            let allocated = metadata.blocks().checked_mul(512).ok_or_else(|| {
                charge.fail_owner();
                io::Error::from(io::ErrorKind::InvalidData)
            })?;
            Ok::<_, io::Error>((metadata, allocated))
        };
        let (mut metadata, mut allocated) = observe(self)?;
        if allocated > bytes {
            self.disk
                .synchronized(file)
                .inspect_err(|_| self.fail_owner())?;
            (metadata, allocated) = observe(self)?;
        }
        if ciphertext_len > self.reserved_len
            || metadata.len() != ciphertext_len
            || bytes > self.bytes
            || allocated > bytes
        {
            self.fail_owner();
            return Err(io::Error::from(io::ErrorKind::InvalidData));
        }
        let mut state = self.disk.lock_state();
        let mut pending = self.disk.device.lock();
        let next = pending
            .checked_sub(self.bytes - self.allocated)
            .and_then(|n| n.checked_add(bytes - allocated));
        let owned = state.bytes.checked_sub(self.bytes - bytes);
        let (Some(next), Some(owned)) = (next, owned) else {
            pending.fail_owner();
            return Err(io::Error::from(io::ErrorKind::InvalidData));
        };
        pending.set_pending(next)?;
        state.bytes = owned;
        self.bytes = bytes;
        self.allocated = allocated;
        self.reserved_len = ciphertext_len;
        Ok(())
    }
}
impl Drop for Charge {
    fn drop(&mut self) {
        if !self.release_on_drop {
            // The installed ScratchDisk remains strongly registered. Its file,
            // extent and pending counts conservatively retain this debt while
            // the physical device is fenced; no allocation is made on drop.
            self.fail_owner();
            return;
        }
        let mut state = self.disk.lock_state();
        let mut pending = self.disk.device.lock();
        let bytes = state.bytes.checked_sub(self.bytes);
        let files = state.files.checked_sub(1);
        let next = pending.checked_sub(self.bytes - self.allocated);
        if let (Some(bytes), Some(files), Some(next)) = (bytes, files, next) {
            if pending.set_pending(next).is_ok() {
                state.bytes = bytes;
                state.files = files;
            }
        } else {
            pending.fail_owner();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scratch_cache_limit_is_required_explicit_and_round_trips_large_values() {
        let mut encoded = serde_json::json!({
            "directory": "/var/lib/kasumi/scratch",
            "max_bytes": 64_u64 << 30,
            "min_free_bytes": 256_u64 << 20,
            "file_allocation_policy": {"maximum_extra_extent_bytes": 0},
        });
        assert!(serde_json::from_value::<ScratchDiskConfig>(encoded.clone()).is_err());
        for limit in [0, 512_u64 << 20, 6_u64 << 30] {
            encoded["native_cache_bytes"] = limit.into();
            let config: ScratchDiskConfig = serde_json::from_value(encoded.clone()).unwrap();
            config.validate().unwrap();
            assert_eq!(config.native_cache_bytes, limit);
            assert_eq!(serde_json::to_value(config).unwrap(), encoded);
        }
    }

    fn disk(directory: &std::path::Path, max_bytes: u64, min_free_bytes: u64) -> Arc<ScratchDisk> {
        disk_with_allowance(directory, max_bytes, min_free_bytes, 0)
    }
    fn disk_with_allowance(
        directory: &std::path::Path,
        max_bytes: u64,
        min_free_bytes: u64,
        allowance: u64,
    ) -> Arc<ScratchDisk> {
        let memory = crate::test_utils::TestDiskMemory::new(16 << 20, 256);
        let config = ScratchDiskConfig {
            directory: directory.to_owned(),
            max_bytes,
            min_free_bytes,
            file_allocation_policy: crate::FileAllocationPolicy::new(allowance).unwrap(),
            native_cache_bytes: 8 << 20,
        };
        crate::test_utils::retry_disk_registry(|| {
            ScratchDisk::open_inner(&config, memory.clone(), DeviceSelection::Isolated)
        })
        .unwrap()
    }

    #[test]
    fn scratch_allocation_policy_is_required_without_a_compatibility_default() {
        let encoded = serde_json::json!({
            "directory": "/var/lib/kasumi/scratch",
            "max_bytes": 64_u64 << 30,
            "min_free_bytes": 256_u64 << 20,
            "native_cache_bytes": 8_u64 << 20,
        });
        assert!(serde_json::from_value::<ScratchDiskConfig>(encoded).is_err());
    }

    #[test]
    fn scratch_allocation_allowance_is_admitted_before_empty_file_creation() {
        let directory = crate::test_utils::private_tempdir().unwrap();
        let disk = disk_with_allowance(directory.path(), 1, 0, 4096);
        assert_eq!(
            disk.file().err().unwrap().kind(),
            io::ErrorKind::StorageFull
        );
        let snapshot = disk.snapshot();
        assert_eq!(snapshot.live_files, 0);
        assert_eq!(snapshot.charged_bytes, 0);
        assert_eq!(snapshot.filesystem_pending_bytes, 0);
        assert!(snapshot.filesystem_admission_ready);
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);

        let directory = crate::test_utils::private_tempdir().unwrap();
        let disk = disk_with_allowance(directory.path(), 1 << 20, 8192, 4096);
        let allowance = disk.file_ceiling(0).unwrap();
        *disk.available_override.lock().unwrap() = Some(8192 + allowance - 1);
        assert_eq!(
            disk.file().err().unwrap().kind(),
            io::ErrorKind::StorageFull
        );
        assert_eq!(disk.snapshot().live_files, 0);
        *disk.available_override.lock().unwrap() = Some(8192 + allowance);
        let (file, charge) = disk.file().unwrap();
        assert_eq!(disk.snapshot().charged_bytes, allowance);
        assert_eq!(disk.snapshot().filesystem_pending_bytes, allowance);
        drop(file);
        drop(charge);
        assert_eq!(disk.snapshot().charged_bytes, 0);
        assert_eq!(disk.snapshot().filesystem_pending_bytes, 0);
    }

    #[test]
    fn scratch_capacity_checks_report_their_own_reason_and_exact_headroom() {
        let counts = |disk: &ScratchDisk| {
            disk.snapshot()
                .capacity_refusals
                .iter()
                .map(|count| (count.check, count.refusals))
                .collect::<Vec<_>>()
        };
        let directory = crate::test_utils::private_tempdir().unwrap();
        let disk = disk_with_allowance(directory.path(), 1, 0, 4096);
        let allowance = disk.file_ceiling(0).unwrap();
        assert_eq!(
            disk.file().err().unwrap().kind(),
            io::ErrorKind::StorageFull
        );
        assert_eq!(
            disk.snapshot().last_capacity_refusal,
            Some(CapacityRefusal {
                check: CapacityCheck::ScratchExtent,
                requested: allowance,
                in_use: 0,
                limit: 1,
                min_free: 0,
                filesystem: None,
            })
        );
        assert_eq!(
            counts(&disk),
            [
                (CapacityCheck::ScratchExtent, 1),
                (CapacityCheck::ScratchFiles, 0),
                (CapacityCheck::ScratchFilesystemFloor, 0),
            ]
        );

        let directory = crate::test_utils::private_tempdir().unwrap();
        let disk = disk_with_allowance(directory.path(), 1 << 20, 8192, 4096);
        let allowance = disk.file_ceiling(0).unwrap();
        *disk.available_override.lock().unwrap() = Some(8192 + allowance - 1);
        let snapshot = disk.snapshot();
        assert_eq!(snapshot.filesystem_min_free_bytes, 8192);
        assert_eq!(
            snapshot.filesystem_headroom_bytes,
            Some(allowance as i64 - 1)
        );
        assert_eq!(
            disk.file().err().unwrap().kind(),
            io::ErrorKind::StorageFull
        );
        let refusal = disk.snapshot().last_capacity_refusal.unwrap();
        assert_eq!(
            refusal,
            CapacityRefusal {
                check: CapacityCheck::ScratchFilesystemFloor,
                requested: allowance,
                in_use: 0,
                limit: 8192 + allowance - 1,
                min_free: 8192,
                filesystem: None,
            }
        );
        assert_eq!(refusal.headroom(), i128::from(allowance) - 1);
        // The margin admits exactly its own size, leaving no headroom.
        *disk.available_override.lock().unwrap() = Some(8192 + allowance);
        assert_eq!(
            disk.snapshot().filesystem_headroom_bytes,
            Some(allowance as i64)
        );
        let (file, mut charge) = disk.file().unwrap();
        assert_eq!(disk.snapshot().filesystem_headroom_bytes, Some(0));
        let grown = disk.file_ceiling(2 * allowance).unwrap();
        assert_eq!(
            charge.grow(2 * allowance).unwrap_err().kind(),
            io::ErrorKind::StorageFull
        );
        assert_eq!(
            disk.snapshot().last_capacity_refusal,
            Some(CapacityRefusal {
                check: CapacityCheck::ScratchFilesystemFloor,
                requested: grown - allowance,
                in_use: allowance,
                limit: 8192 + allowance,
                min_free: 8192,
                filesystem: None,
            })
        );
        assert_eq!(
            counts(&disk),
            [
                (CapacityCheck::ScratchExtent, 0),
                (CapacityCheck::ScratchFiles, 0),
                (CapacityCheck::ScratchFilesystemFloor, 2),
            ]
        );
        drop(file);
        drop(charge);
        *disk.available_override.lock().unwrap() = None;
    }

    #[test]
    fn scratch_allocation_acquired_failure_retains_allowance_and_fences_owner() {
        let directory = crate::test_utils::private_tempdir().unwrap();
        let disk = disk_with_allowance(directory.path(), 1 << 20, 0, 4096);
        let allowance = disk.file_ceiling(0).unwrap();
        *disk.after_file_open_error.lock().unwrap() = Some(io::ErrorKind::PermissionDenied.into());
        assert_eq!(
            disk.file().err().unwrap().kind(),
            io::ErrorKind::PermissionDenied
        );
        let snapshot = disk.snapshot();
        assert_eq!(snapshot.live_files, 1);
        assert_eq!(snapshot.charged_bytes, allowance);
        assert_eq!(snapshot.filesystem_pending_bytes, allowance);
        assert!(!snapshot.filesystem_admission_ready);
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
        assert!(disk.file().is_err());
        assert_eq!(disk.snapshot().charged_bytes, allowance);
    }

    #[test]
    fn scratch_allocation_observes_extra_blocks_within_prepaid_ceiling() {
        let directory = crate::test_utils::private_tempdir().unwrap();
        let disk = disk_with_allowance(directory.path(), 1 << 20, 0, 4096);
        let (file, mut charge) = disk.file().unwrap();
        // Production observation: EOF 28,952, rounded 32,768, allocated 36,864.
        // Scale the extra block for this test host's filesystem allocation unit.
        let eof = 28_952;
        let base = disk.rounded(eof).unwrap();
        let allowance = disk.file_ceiling(0).unwrap();
        charge.grow(eof).unwrap();
        assert_eq!(disk.snapshot().charged_bytes, base + allowance);
        charge.observe_extent(eof, base + allowance).unwrap();
        assert_eq!(disk.snapshot().filesystem_pending_bytes, 0);
        assert!(disk.snapshot().filesystem_admission_ready);
        charge.observe_extent(eof, base).unwrap();
        assert_eq!(disk.snapshot().filesystem_pending_bytes, allowance);
        assert_eq!(disk.snapshot().charged_bytes, base + allowance);
        drop(file);
        drop(charge);
        assert_eq!(disk.snapshot().charged_bytes, 0);
        assert_eq!(disk.snapshot().filesystem_pending_bytes, 0);
    }

    #[test]
    fn scratch_allocation_overrun_still_fences_the_owner() {
        let directory = crate::test_utils::private_tempdir().unwrap();
        let disk = disk_with_allowance(directory.path(), 1 << 20, 0, 4096);
        let (file, mut charge) = disk.file().unwrap();
        charge.grow(28_952).unwrap();
        let admitted = disk.snapshot().charged_bytes;
        assert_eq!(
            charge
                .observe_extent(28_952, admitted + 512)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        assert!(!disk.snapshot().filesystem_admission_ready);
        assert_eq!(disk.snapshot().charged_bytes, admitted);
        drop(file);
        drop(charge);
    }

    #[test]
    fn scratch_allocation_allowance_never_authorizes_logical_eof_growth() {
        for settle in [false, true] {
            let directory = crate::test_utils::private_tempdir().unwrap();
            let disk = disk_with_allowance(directory.path(), 1 << 20, 0, 4096);
            let (file, mut charge) = disk.file().unwrap();
            charge.grow(1).unwrap();
            file.set_len(2).unwrap();
            let result = if settle {
                charge.shrink(&file, 2)
            } else {
                charge.observe(&file)
            };
            assert_eq!(result.unwrap_err().kind(), io::ErrorKind::InvalidData);
            assert!(!disk.snapshot().filesystem_admission_ready);
            drop(file);
            drop(charge);
        }
    }

    #[test]
    fn scratch_allocation_shrink_keeps_standing_allowance_until_file_retirement() {
        let directory = crate::test_utils::private_tempdir().unwrap();
        let disk = disk_with_allowance(directory.path(), 1 << 20, 0, 4096);
        let (file, mut charge) = disk.file().unwrap();
        let allowance = disk.file_ceiling(0).unwrap();
        charge.grow(28_952).unwrap();
        file.set_len(0).unwrap();
        charge.shrink(&file, 0).unwrap();
        assert_eq!(disk.snapshot().charged_bytes, allowance);
        assert_eq!(disk.snapshot().filesystem_pending_bytes, allowance);
        drop(file);
        drop(charge);
        assert_eq!(disk.snapshot().charged_bytes, 0);
    }
    #[test]
    fn physical_filesystem_capacity_is_measured_on_the_installed_directory() {
        let directory = crate::test_utils::private_tempdir().unwrap();
        let disk = disk(directory.path(), 1 << 20, 0);
        let sample = disk.snapshot();
        let total = sample.filesystem_total_bytes.expect("physical total");
        let used = sample.filesystem_used_bytes.expect("physical used");
        assert!(total > 0);
        assert!(used <= total);
        assert!(sample.filesystem_available_bytes.expect("available") <= total);
    }

    #[test]
    fn physical_directory_reopens_share_budget_and_cannot_change_it() {
        let fixture_directory = crate::test_utils::private_tempdir().unwrap();
        let disk = disk(fixture_directory.path(), 1 << 20, 0);
        let same = crate::test_utils::retry_disk_registry(|| {
            ScratchDisk::open_fixture(&disk.config, disk.memory().clone())
        })
        .unwrap();
        assert!(Arc::ptr_eq(&disk, &same));
        assert_eq!(disk.native_cache_config().byte_limit, 8 << 20);
        assert_eq!(disk.snapshot().native_cache_bytes, 8 << 20);
        let mut changed = disk.config.clone();
        changed.max_bytes += 1;
        assert!(
            crate::test_utils::retry_disk_registry(|| ScratchDisk::open_fixture(
                &changed,
                disk.memory().clone()
            ))
            .is_err()
        );
        let mut changed = disk.config.clone();
        changed.native_cache_bytes += 1;
        assert!(
            crate::test_utils::retry_disk_registry(|| ScratchDisk::open_fixture(
                &changed,
                disk.memory().clone()
            ))
            .is_err()
        );
        let (file, mut charge) = disk.file().unwrap();
        charge.grow(1 << 20).unwrap();
        assert_eq!(same.snapshot().charged_bytes, 1 << 20);
        drop(file);
        drop(charge);
        assert_eq!(same.snapshot().charged_bytes, 0);
    }
    #[test]
    fn pending_files_share_filesystem_promises_and_keep_recovery_reserve() {
        let fixture_directory = crate::test_utils::private_tempdir().unwrap();
        let disk = disk(fixture_directory.path(), 1 << 20, 1 << 16);
        let (file, mut charge) = disk.file().unwrap();
        let baseline = disk.snapshot().filesystem_pending_bytes;
        *disk.available_override.lock().unwrap() = Some(baseline + (1 << 17));
        charge.grow(1 << 16).unwrap();
        let (second_file, mut second) = disk.file().unwrap();
        assert_eq!(
            second.grow(1).unwrap_err().kind(),
            io::ErrorKind::StorageFull
        );
        assert_eq!(disk.snapshot().charged_bytes, 1 << 16);
        drop(file);
        drop(charge);
        second.grow(1 << 16).unwrap();
        drop(second_file);
        drop(second);
        assert_eq!(disk.snapshot().live_files, 0);
    }

    #[test]
    fn separate_governors_cannot_double_spend_filesystem_promises() {
        let fixture_directory = crate::test_utils::private_tempdir().unwrap();
        let first = disk(fixture_directory.path(), 1 << 20, 1 << 16);
        let directory = crate::test_utils::private_tempdir().unwrap();
        let config = ScratchDiskConfig {
            directory: directory.path().join("scratch"),
            max_bytes: 1 << 20,
            min_free_bytes: 1 << 16,
            file_allocation_policy: crate::FileAllocationPolicy::new(0).unwrap(),
            native_cache_bytes: 8 << 20,
        };
        let second = crate::test_utils::retry_disk_registry(|| {
            ScratchDisk::open_inner(
                &config,
                first.memory().clone(),
                DeviceSelection::Existing(first.device.share(config.min_free_bytes)),
            )
        })
        .unwrap();
        *first.available_override.lock().unwrap() = Some(1 << 17);
        *second.available_override.lock().unwrap() = Some(1 << 17);
        let (first_file, mut first_charge) = first.file().unwrap();
        let (second_file, mut second_charge) = second.file().unwrap();
        first_charge.grow(1 << 16).unwrap();
        assert!(second_charge.grow(1 << 16).is_err());
        assert_eq!(second.snapshot().charged_bytes, 0);
        assert_eq!(second.snapshot().filesystem_pending_bytes, 1 << 16);
        drop(first_file);
        drop(first_charge);
        second_charge.grow(1 << 16).unwrap();
        assert_eq!(second.snapshot().charged_bytes, 1 << 16);
        drop(second_file);
        drop(second_charge);
        assert_eq!(first.snapshot().filesystem_pending_bytes, 0);
    }
    #[test]
    fn pinned_directory_survives_path_substitution_without_using_replacement() {
        let fixture_directory = crate::test_utils::private_tempdir().unwrap();
        let disk = disk(fixture_directory.path(), 1 << 20, 0);
        let original = disk.config.directory.with_extension("held");
        std::fs::rename(&disk.config.directory, &original).unwrap();
        crate::private_files::create_directory(&disk.config.directory).unwrap();
        let (file, charge) = disk.file().unwrap();
        assert_eq!(file.metadata().unwrap().nlink(), 0);
        assert_eq!(
            std::fs::read_dir(&disk.config.directory).unwrap().count(),
            0
        );
        assert_eq!(std::fs::read_dir(&original).unwrap().count(), 0);
        drop(file);
        drop(charge);
        std::fs::remove_dir(original).unwrap();
    }
    #[test]
    fn rejects_symlinks_and_overflowing_configuration() {
        let root = tempfile::tempdir().unwrap();
        let actual = root.path().join("actual");
        crate::private_files::create_directory(&actual).unwrap();
        let link = root.path().join("link");
        std::os::unix::fs::symlink(actual, &link).unwrap();
        let config = ScratchDiskConfig {
            directory: link,
            max_bytes: 1,
            min_free_bytes: 0,
            file_allocation_policy: crate::FileAllocationPolicy::new(0).unwrap(),
            native_cache_bytes: 8 << 20,
        };
        let memory = crate::test_utils::TestDiskMemory::new(1 << 20, 32);
        assert!(
            crate::test_utils::retry_disk_registry(|| {
                ScratchDisk::open_fixture(&config, memory.clone())
            })
            .is_err()
        );
        assert!(
            ScratchDiskConfig {
                directory: root.path().to_owned(),
                max_bytes: i64::MAX as u64,
                min_free_bytes: u64::MAX,
                file_allocation_policy: crate::FileAllocationPolicy::new(0).unwrap(),
                native_cache_bytes: 8 << 20,
            }
            .validate()
            .is_err()
        );
    }

    #[test]
    fn concurrent_spools_cannot_each_spend_the_aggregate_budget() {
        use std::{io::Write, sync::Barrier};
        let fixture_directory = crate::test_utils::private_tempdir().unwrap();
        let disk = disk(fixture_directory.path(), 1 << 20, 0);
        let barrier = Arc::new(Barrier::new(33));
        let mut workers = Vec::new();
        for _ in 0..32 {
            let disk = disk.clone();
            let barrier = barrier.clone();
            workers.push(std::thread::spawn(move || {
                let mut spool = crate::EncryptedSpool::new(&disk, 1 << 20).unwrap();
                let accepted = spool.write_all(&[19]).is_ok();
                assert_eq!(spool.len(), u64::from(accepted));
                barrier.wait();
                barrier.wait();
                accepted
            }));
        }
        barrier.wait();
        let unit = disk.rounded((64 << 10) + 40).unwrap();
        let capacity = disk.config.max_bytes / unit;
        assert_eq!(disk.snapshot().charged_bytes, capacity * unit);
        barrier.wait();
        let accepted = workers
            .into_iter()
            .map(|worker| u64::from(worker.join().unwrap()))
            .sum::<u64>();
        assert_eq!(accepted, capacity);
        assert_eq!(disk.snapshot().charged_bytes, 0);
        assert_eq!(disk.snapshot().live_files, 0);
    }

    #[test]
    fn immutable_image_readers_retain_capacity_until_the_last_owner_drains() {
        use std::io::Read;
        let fixture_directory = crate::test_utils::private_tempdir().unwrap();
        let disk = disk(fixture_directory.path(), 1 << 20, 0);
        let image = crate::SnapshotImage::capture(&disk, 128 << 10, |writer| {
            writer.write_all(&[37; 128 << 10])?;
            Ok(())
        })
        .unwrap();
        let charge = disk.snapshot().charged_bytes;
        assert!(charge > image.len());
        assert!(Arc::ptr_eq(image.disk(), &disk));
        let mut reader = image.reader();
        let clone = image.clone();
        drop(image);
        drop(clone);
        assert_eq!(disk.snapshot().charged_bytes, charge);
        let mut bytes = [0; 128];
        reader.read_exact(&mut bytes).unwrap();
        assert_eq!(bytes, [37; 128]);
        drop(reader);
        assert_eq!(disk.snapshot().charged_bytes, 0);
    }

    #[test]
    fn truncation_and_rejected_growth_preserve_exact_file_charges() {
        use std::io::{Read, Seek, Write};
        let fixture_directory = crate::test_utils::private_tempdir().unwrap();
        let disk = disk(fixture_directory.path(), 1 << 20, 0);
        let mut spool = crate::EncryptedSpool::new(&disk, 8 << 20).unwrap();
        spool.write_all(&[73; 128 << 10]).unwrap();
        spool.flush().unwrap();
        let charged = disk.snapshot().charged_bytes;
        // reserve failure must not mutate the existing logical bytes or extent.
        let (file, mut competing) = disk.file().unwrap();
        competing.grow((1 << 20) - charged).unwrap();
        assert!(spool.write_all(&[0]).is_err());
        assert_eq!(spool.len(), 128 << 10);
        drop(file);
        drop(competing);
        assert_eq!(disk.snapshot().charged_bytes, charged);
        spool.resize(7).unwrap();
        let one_block = disk.rounded((64 << 10) + 40).unwrap();
        assert_eq!(disk.snapshot().charged_bytes, one_block);
        spool.rewind().unwrap();
        let mut bytes = Vec::new();
        spool.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes, [73; 7]);
        spool.resize(0).unwrap();
        assert_eq!(disk.snapshot().charged_bytes, 0);
    }
}

#[cfg(test)]
mod memory_tests {
    use super::*;
    use crate::test_utils::TestDiskMemory;

    fn total(config: &ScratchDiskConfig) -> u64 {
        let required = ScratchDisk::memory_requirements(config).unwrap();
        [
            required.owner_bytes,
            required.registry_bytes,
            required.device_bytes,
            required.registration_bytes,
        ]
        .into_iter()
        .map(|bytes| TestDiskMemory::required_reservation_bytes(bytes).unwrap())
        .try_fold(0_u64, u64::checked_add)
        .unwrap()
    }
    fn config(directory: &tempfile::TempDir, name: &str) -> ScratchDiskConfig {
        ScratchDiskConfig {
            directory: directory.path().join(name),
            max_bytes: 1 << 20,
            min_free_bytes: 0,
            file_allocation_policy: crate::FileAllocationPolicy::new(0).unwrap(),
            native_cache_bytes: 8 << 20,
        }
    }

    #[test]
    fn scratch_metadata_denial_precedes_directory_creation() {
        let directory = tempfile::tempdir().unwrap();
        let config = config(&directory, "not-created");
        let required = ScratchDisk::memory_requirements(&config).unwrap();
        let memory = TestDiskMemory::new(
            TestDiskMemory::required_bookkeeping_bytes(4).unwrap()
                + TestDiskMemory::required_reservation_bytes(required.owner_bytes).unwrap()
                - 1,
            4,
        );
        assert!(
            crate::test_utils::retry_disk_registry(|| ScratchDisk::open_fixture(
                &config,
                memory.clone()
            ))
            .is_err()
        );
        assert!(!config.directory.exists());
        assert_eq!(memory.snapshot().used_bytes, 0);
        assert_eq!(memory.snapshot().attempts, 1);
    }

    #[test]
    fn installed_scratch_reuse_keeps_metadata_funded_after_public_strong_handles_drop() {
        let directory = tempfile::tempdir().unwrap();
        let config = config(&directory, "scratch");
        let memory = TestDiskMemory::new(
            TestDiskMemory::required_bookkeeping_bytes(4).unwrap() + total(&config),
            4,
        );
        let disk = crate::test_utils::retry_disk_registry(|| {
            ScratchDisk::open_fixture(&config, memory.clone())
        })
        .unwrap();
        let held = memory.snapshot();
        assert_eq!(held.used_bytes, total(&config));
        assert_eq!(held.live_reservations, 4);
        let same = crate::test_utils::retry_disk_registry(|| {
            ScratchDisk::open_fixture(&config, memory.clone())
        })
        .unwrap();
        assert!(Arc::ptr_eq(&disk, &same));
        assert_eq!(memory.snapshot(), held);
        let foreign = TestDiskMemory::new(
            TestDiskMemory::required_bookkeeping_bytes(4).unwrap() + total(&config),
            4,
        );
        assert!(
            crate::test_utils::retry_disk_registry(|| ScratchDisk::open_fixture(
                &config,
                foreign.clone()
            ))
            .is_err()
        );
        assert_eq!(foreign.snapshot().attempts, 0);
        let mut different = config.clone();
        different.max_bytes += 1;
        assert!(
            crate::test_utils::retry_disk_registry(|| ScratchDisk::open_fixture(
                &different,
                memory.clone()
            ))
            .is_err()
        );
        assert_eq!(memory.snapshot(), held);
        let external_weak = Arc::downgrade(&disk);
        drop(same);
        assert_eq!(memory.snapshot(), held);
        drop(disk);
        assert_eq!(memory.snapshot(), held);
        let retained = external_weak
            .upgrade()
            .expect("installed registry retains actual owner");
        let reopened = crate::test_utils::retry_disk_registry(|| {
            ScratchDisk::open_fixture(&config, memory.clone())
        })
        .unwrap();
        assert!(Arc::ptr_eq(&retained, &reopened));
        assert_eq!(memory.snapshot(), held);
        drop(retained);
        drop(reopened);
        drop(external_weak);
        assert_eq!(memory.snapshot(), held);
    }

    #[test]
    fn fixture_directory_custody_stays_with_caller_while_metadata_stays_installed() {
        let directory = crate::test_utils::private_tempdir().unwrap();
        let path = directory.path().to_owned();
        let memory = TestDiskMemory::new(1 << 20, 4);
        let disk = ScratchDisk::fixture(&path, memory.clone());
        let observer = Arc::downgrade(&disk);
        let held = memory.snapshot();
        drop(disk);
        assert!(path.exists());
        assert_eq!(memory.snapshot(), held);
        drop(directory);
        assert!(!path.exists());
        assert!(observer.upgrade().is_some());
        assert_eq!(memory.snapshot(), held);
    }

    #[test]
    fn scratch_file_release_does_not_release_installed_owner_or_registry_memory() {
        use std::io::Write;
        let directory = tempfile::tempdir().unwrap();
        let config = config(&directory, "scratch");
        let memory = TestDiskMemory::new(
            TestDiskMemory::required_bookkeeping_bytes(4).unwrap() + total(&config),
            4,
        );
        let disk = crate::test_utils::retry_disk_registry(|| {
            ScratchDisk::open_fixture(&config, memory.clone())
        })
        .unwrap();
        let held = memory.snapshot();
        let mut spool = crate::EncryptedSpool::new(&disk, 1 << 20).unwrap();
        spool.write_all(b"a real encrypted scratch file").unwrap();
        spool.flush().unwrap();
        assert_eq!(disk.snapshot().live_files, 1);
        assert!(disk.snapshot().charged_bytes > 0);
        drop(spool);
        assert_eq!(disk.snapshot().live_files, 0);
        assert_eq!(disk.snapshot().charged_bytes, 0);
        assert_eq!(disk.snapshot().filesystem_pending_bytes, 0);
        assert_eq!(memory.snapshot(), held);
        drop(disk);
        assert_eq!(memory.snapshot(), held);
    }
}

#[cfg(test)]
mod registry_busy_tests {
    use super::*;
    #[test]
    fn busy_scratch_registry_does_not_allocate_admit_or_create_directory() {
        let temporary = tempfile::tempdir().unwrap();
        let config = ScratchDiskConfig {
            directory: temporary.path().join("not-created"),
            max_bytes: 1 << 20,
            min_free_bytes: 0,
            file_allocation_policy: crate::FileAllocationPolicy::new(0).unwrap(),
            native_cache_bytes: 8 << 20,
        };
        let memory = crate::test_utils::TestDiskMemory::new(
            crate::test_utils::TestDiskMemory::required_bookkeeping_bytes(1).unwrap() + 1,
            1,
        );
        let guard = registry().lock();
        let (result, allocations) =
            crate::allocation_tests::measure(|| ScratchDisk::open_fixture(&config, memory.clone()));
        assert!(matches!(result, Err(DiskOpenError::RegistryBusy)));
        assert_eq!(allocations, 0);
        assert_eq!(memory.snapshot().attempts, 0);
        assert!(!config.directory.exists());
        drop(guard);
    }
}

#[path = "scratch_transaction_space.rs"]
pub(crate) mod transaction;
