//! Compare a document with an earlier version of it.
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use wordcraft_engine::Session;

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A folder only this user can read, removed with what it holds.
pub(crate) struct Private(pub(crate) PathBuf);
impl Private {
    pub(crate) fn new() -> Result<Self, String> {
        loop {
            let path = std::env::temp_dir().join(format!(
                "leaf-private-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let mut builder = std::fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            match builder.create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.to_string()),
            }
        }
    }
}
impl Drop for Private {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A new document with what changed from the file at `earlier` to `current`, as changes that can
/// be accepted or rejected, and how many there are. Neither of the two is modified.
pub fn compare(earlier: &Path, current: &Session) -> Result<(Session, u64), String> {
    let protected = || {
        crate::t!("Documents with a password cannot be compared. Remove the password first.")
            .to_owned()
    };
    // The engine reads the revised document from a file, and that one would not be encrypted.
    if current.password.is_some() {
        return Err(protected());
    }
    let mut result = crate::open_document(earlier).map_err(|error| {
        if wordcraft_engine::io::needs_password(&error) {
            protected()
        } else {
            error
        }
    })?;
    let folder = Private::new()?;
    let revised = folder.0.join("revised.docx");
    Session::new(current.doc.clone())
        .run("file.save", &json!({"path": revised, "copy": true}))
        .map_err(|e| e.to_string())?;
    let done = result
        .run(
            "review.compare",
            &json!({"path": revised, "author": current.author}),
        )
        .map_err(|e| e.to_string())?;
    let changes = done["changes"].as_u64().unwrap_or(0);
    // A document of its own: saving it must never write over the earlier version.
    let mut session = Session::new(result.doc.clone());
    session.author = current.author.clone();
    Ok((session, changes))
}
