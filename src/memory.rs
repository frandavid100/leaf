//! Keeping only the memory that is in use.

/// Have glibc keep little of what is freed. To be called before starting any thread.
///
/// Every thread takes its memory from one place. By default each has its own and keeps in all of
/// them what was once used, so a document read in one thread and shown in another took twice the
/// room. Leaf's threads seldom ask for memory at once, so sharing it costs them nothing.
///
/// Large blocks (pictures, whole pages) go back to the system as soon as they are freed. By default
/// the first one freed raises that size to its own, up to 32 MB, and the blocks that follow leave
/// gaps. The line drawn for a letter is smaller, and stays at hand: below 2 MB letters took longer.
/// The rest waits for [`release_unused`].
pub fn keep_little() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        const M_TRIM_THRESHOLD: i32 = -1;
        const M_MMAP_THRESHOLD: i32 = -3;
        const M_ARENA_MAX: i32 = -8;
        const LARGE: i32 = 2 * 1024 * 1024;
        const KEPT: i32 = 16 * 1024 * 1024;
        unsafe extern "C" {
            fn mallopt(param: i32, value: i32) -> i32;
        }
        // SAFETY: mallopt only sets parameters of the allocator, here within their range.
        unsafe {
            mallopt(M_ARENA_MAX, 1);
            mallopt(M_MMAP_THRESHOLD, LARGE);
            mallopt(M_TRIM_THRESHOLD, KEPT);
        }
    }
}

/// Return to the system what glibc keeps after freeing it. Reading, checking and saving a
/// document use other threads, and each one keeps what it once needed: tens of megabytes with a
/// long document. So does the renderer for a whole page. The work is done apart, as it takes a few milliseconds.
pub fn release_unused() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        unsafe extern "C" {
            fn malloc_trim(pad: usize) -> i32;
        }
        let _ = std::thread::Builder::new()
            .name("leaf-memory".into())
            .spawn(|| {
                wordcraft_render::release_kept();
                // SAFETY: malloc_trim has no preconditions and may be called from any thread.
                unsafe {
                    malloc_trim(0);
                }
            });
    }
}
