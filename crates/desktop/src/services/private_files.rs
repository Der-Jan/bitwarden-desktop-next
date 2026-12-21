//! Bounded reads and atomic writes for per-user application files.
use std::{
    fs,
    io::{self, Write},
    path::Path,
};
use uuid::Uuid;

pub fn private_dir(root: &Path) -> io::Result<()> {
    if let Ok(meta) = fs::symlink_metadata(root)
        && (!meta.is_dir() || meta.file_type().is_symlink())
    {
        return Err(io::Error::other(
            "Storage directory is not a regular directory",
        ));
    }
    let mut b = fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(0o700);
    }
    b.create(root)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(root, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}
pub fn atomic_write(root: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    private_dir(root)?;
    let target = root.join(name);
    if fs::symlink_metadata(&target).is_ok_and(|m| !m.is_file() || m.file_type().is_symlink()) {
        return Err(io::Error::other("Storage target is not a regular file"));
    }
    let tmp = root.join(format!(".write-{}.tmp", Uuid::new_v4()));
    let result = (|| {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut f = options.open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, target)?;
        sync_dir(root)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
pub fn sync_dir(root: &Path) -> io::Result<()> {
    #[cfg(unix)]
    fs::File::open(root)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = root;
    Ok(())
}
pub fn read_bounded(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let meta = fs::symlink_metadata(path).map_err(|_| "Local file is unavailable")?;
    if !meta.is_file() || meta.file_type().is_symlink() || meta.len() > limit {
        return Err("Local file has an invalid type or is too large".into());
    }
    let mut out = Vec::new();
    fs::File::open(path)
        .map_err(|_| "Local file is unavailable")?
        .take(limit + 1)
        .read_to_end(&mut out)
        .map_err(|_| "Could not read local file")?;
    if out.len() as u64 > limit {
        return Err("Local file is too large".into());
    }
    Ok(out)
}
