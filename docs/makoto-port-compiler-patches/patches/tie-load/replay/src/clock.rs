//! CPU time, cycles and instructions of the calling thread or of the process, with the
//! core type they ran on. The thread half is the reader of kasumi-query's paired_bench.
use std::ops::Sub;

#[derive(Clone, Copy, Default)]
#[repr(C)]
struct Usage {
    instructions: u64,
    cycles: u64,
    user: u64,
    system: u64,
    energy: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct Reading {
    pub nanoseconds: f64,
    pub cycles: f64,
    pub instructions: f64,
    /// Time on performance cores; after a subtraction, its share of the whole.
    pub performance: f64,
    total: f64,
}

impl Sub for Reading {
    type Output = Reading;
    fn sub(self, before: Reading) -> Reading {
        let total = self.total - before.total;
        Reading {
            nanoseconds: self.nanoseconds - before.nanoseconds,
            cycles: self.cycles - before.cycles,
            instructions: self.instructions - before.instructions,
            performance: (self.performance - before.performance) / total,
            total,
        }
    }
}

pub fn thread() -> Reading {
    #[derive(Default)]
    #[repr(C)]
    struct Counts {
        types: u16,
        reserved: [u16; 3],
        usage: [Usage; 2],
    }
    // PROC_PIDTHREADCOUNTS of XNU's bsd/sys/proc_info_private.h.
    const THREAD_COUNTS: libc::c_int = 34;
    let mut counts = Counts::default();
    let size = size_of::<Counts>() as libc::c_int;
    let mut id = 0;
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: every pointer is writable for the call, and the kernel writes `size` bytes.
    unsafe {
        libc::pthread_threadid_np(0, &mut id);
        let written = libc::proc_pidinfo(
            libc::getpid(),
            THREAD_COUNTS,
            id,
            (&raw mut counts).cast(),
            size,
        );
        assert!(written == size && counts.types == 2, "thread counters unavailable");
        assert_eq!(libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t), 0);
    }
    let [fast, slow] = counts.usage.map(|u| (u.user + u.system) as f64);
    Reading {
        nanoseconds: t.tv_sec as f64 * 1e9 + t.tv_nsec as f64,
        cycles: counts.usage.iter().map(|u| u.cycles).sum::<u64>() as f64,
        instructions: counts.usage.iter().map(|u| u.instructions).sum::<u64>() as f64,
        performance: fast,
        total: fast + slow,
    }
}

#[allow(deprecated)]
pub fn process() -> Reading {
    // struct rusage_info_v6 of sys/resource.h: a UUID, then 64-bit fields.
    #[repr(C)]
    struct Info {
        uuid: [u8; 16],
        fields: [u64; 60],
    }
    const RUSAGE_INFO_V6: libc::c_int = 6;
    unsafe extern "C" {
        fn proc_pid_rusage(pid: libc::c_int, flavor: libc::c_int, buffer: *mut Info) -> libc::c_int;
    }
    let mut info = Info {
        uuid: [0; 16],
        fields: [0; 60],
    };
    // SAFETY: the buffer is larger than the structure of this flavor.
    assert_eq!(
        unsafe { proc_pid_rusage(libc::getpid(), RUSAGE_INFO_V6, &mut info) },
        0
    );
    // Fields count from ri_user_time = 0 in the SDK's header.
    let field = |i: usize| info.fields[i] as f64;
    let total = field(0) + field(1);
    let mut base = libc::mach_timebase_info { numer: 0, denom: 0 };
    // SAFETY: the pointer is writable.
    unsafe {
        libc::mach_timebase_info(&mut base)
    };
    Reading {
        nanoseconds: total * f64::from(base.numer) / f64::from(base.denom),
        cycles: field(30),
        instructions: field(29),
        performance: field(36) + field(37),
        total,
    }
}

/// Ask for the class whose threads macOS keeps on performance cores while it can.
pub fn prefer_performance_cores() {
    unsafe extern "C" {
        fn pthread_set_qos_class_self_np(class: u32, priority: libc::c_int) -> libc::c_int;
    }
    const USER_INTERACTIVE: u32 = 0x21;
    // SAFETY: the call takes no pointers and affects the calling thread only.
    unsafe { pthread_set_qos_class_self_np(USER_INTERACTIVE, 0) };
}
