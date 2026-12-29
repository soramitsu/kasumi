//! `cargo bench -p kasumi-frozen-run --features makoto-blocks,test-utils --bench blocks -- find`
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
    let only = std::env::args()
        .skip(1)
        .find(|argument| argument != "--bench");
    kasumi_frozen_run::blocks_bench::run(&only.unwrap_or_default());
}
