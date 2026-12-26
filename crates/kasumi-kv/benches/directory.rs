//! `cargo bench -p kasumi-kv --features makoto-directory,test-utils --bench directory -- operations`
fn main() {
    // Ask for performance cores. Without this most long batches on a loaded
    // host move between the core types and count for neither.
    #[cfg(target_os = "macos")]
    // SAFETY: this changes only the scheduling class of the calling thread.
    let status = unsafe {
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0)
    };
    #[cfg(target_os = "macos")]
    assert_eq!(status, 0, "the scheduling class was refused");
    let mut arguments = std::env::args()
        .skip(1)
        .filter(|argument| argument != "--bench");
    let group = arguments.next().unwrap_or_else(|| "operations".into());
    kasumi_kv::directory_bench::run(&group, &arguments.next().unwrap_or_default());
}
