//! The assistant's conversations about each document, so they are there when it is opened again.
//! Kept with Leaf's state, never inside the document: whoever receives it does not get them.
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const LIMIT: usize = 50;

fn folder() -> PathBuf {
    let recovery = crate::preferences::recovery_root();
    recovery.parent().unwrap_or(&recovery).join("conversations")
}

/// The name of the document and the file for its conversations. The hash only has to be the
/// same every time: the name inside is what counts.
fn place(path: &Path) -> Option<(String, PathBuf)> {
    let name = path.canonicalize().ok()?.to_str()?.to_owned();
    let hash = name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    let file = folder().join(format!("{hash:016x}.json"));
    Some((name, file))
}

pub fn load(path: &Path) -> Vec<Value> {
    let read = |(name, file): (String, PathBuf)| {
        let saved: Value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
        (saved["file"] == name.as_str()).then(|| saved["conversations"].as_array().cloned())?
    };
    place(path).and_then(read).unwrap_or_default()
}

/// Replace the ones of this document. Without any, nothing is left of them.
pub fn save(path: &Path, conversations: &[Value]) -> std::io::Result<()> {
    let Some((name, file)) = place(path) else {
        return Ok(());
    };
    if conversations.is_empty() {
        return match std::fs::remove_file(file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    }
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    // They have parts of the document: only for this user.
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder())?;
    let temporary = file.with_extension(format!("{}.tmp", std::process::id()));
    let all = json!({"file": name, "conversations": conversations});
    std::fs::write(&temporary, all.to_string())?;
    std::fs::rename(temporary, file)?;
    forget_old();
    Ok(())
}

fn forget_old() {
    let Ok(files) = std::fs::read_dir(folder()) else {
        return;
    };
    let mut files: Vec<_> = files
        .flatten()
        .filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path())))
        .collect();
    files.sort();
    let extra = files.len().saturating_sub(LIMIT);
    for (_, file) in &files[..extra] {
        let _ = std::fs::remove_file(file);
    }
}

pub fn forget_all() {
    let _ = std::fs::remove_dir_all(folder());
}
