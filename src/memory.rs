//! Giving back the memory that is no longer in use.

/// Return to the system what glibc keeps after freeing it. Reading, checking and saving a
/// document use other threads, and each one keeps what it once needed: tens of megabytes with a
/// long document. The work is done apart, as it takes a few milliseconds.
pub fn release_unused() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        unsafe extern "C" {
            fn malloc_trim(pad: usize) -> i32;
        }
        let _ = std::thread::Builder::new()
            .name("leaf-memory".into())
            // SAFETY: malloc_trim has no preconditions and may be called from any thread.
            .spawn(|| unsafe {
                malloc_trim(0);
            });
    }
}
