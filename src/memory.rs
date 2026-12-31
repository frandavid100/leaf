//! Keeping only the memory that is in use.

/// Have every thread take its memory from one place. By default glibc gives each thread its own
/// and keeps in all of them what was once used, so a document read in one thread and shown in
/// another took twice the room. Leaf's threads seldom ask for memory at once, so sharing it
/// costs them nothing. To be called before starting any thread.
pub fn share_among_threads() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        const M_ARENA_MAX: i32 = -8;
        unsafe extern "C" {
            fn mallopt(param: i32, value: i32) -> i32;
        }
        // SAFETY: mallopt only sets a parameter of the allocator, here within its range.
        unsafe {
            mallopt(M_ARENA_MAX, 1);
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
