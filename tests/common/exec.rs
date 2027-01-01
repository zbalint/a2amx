use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};

/// Writes a file that a test will execute, without this process ever holding a writable
/// descriptor for it: a fork on another test thread would copy the descriptor, and running the
/// file would then fail with "text file busy".
pub fn write_executable(path: &Path, contents: impl AsRef<[u8]>, mode: u32) {
    let mut child = Command::new("/bin/sh")
        .args(["-c", "exec /bin/cat > \"$1\"", "sh"])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("spawn writer for {}: {error}", path.display()));
    let write_result = child
        .stdin
        .take()
        .ok_or_else(|| std::io::Error::other("writer stdin missing"))
        .and_then(|mut stdin| stdin.write_all(contents.as_ref()));
    let status = child
        .wait()
        .unwrap_or_else(|error| panic!("wait for writer for {}: {error}", path.display()));
    if let Err(error) = write_result {
        panic!("write {} failed: {error}", path.display());
    }
    assert!(
        status.success(),
        "writer for {} exited with {status}",
        path.display()
    );
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
        .unwrap_or_else(|error| panic!("chmod {} to {mode:o}: {error}", path.display()));
}
