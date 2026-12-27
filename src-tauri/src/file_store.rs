use std::fs;
use std::io;
use std::path::Path;

#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn MoveFileExW(existing_path: *const u16, new_path: *const u16, flags: u32) -> i32;
}

pub(crate) fn save_atomically(path: &Path, content: &str) -> io::Result<()> {
    save_atomically_with(path, content, replace_file)
}

fn save_atomically_with<F>(path: &Path, content: &str, replace: F) -> io::Result<()>
where
    F: FnOnce(&Path, &Path) -> io::Result<()>,
{
    // 临时文件必须与目标同目录，避免跨卷替换退化为复制并破坏原子性。
    let temporary_path = path.with_extension("recordly.tmp");
    fs::write(&temporary_path, content)?;
    replace(&temporary_path, path)
}

#[cfg(not(windows))]
fn replace_file(temporary_path: &Path, target_path: &Path) -> io::Result<()> {
    fs::rename(temporary_path, target_path)
}

#[cfg(windows)]
fn replace_file(temporary_path: &Path, target_path: &Path) -> io::Result<()> {
    const REPLACE_AND_WRITE_THROUGH: u32 = 0x1 | 0x8;

    let source: Vec<u16> = temporary_path
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    let target: Vec<u16> = target_path
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    // 不预删旧文件；REPLACE_EXISTING 原子替换，WRITE_THROUGH 落盘后返回。
    // 两个宽字符缓冲区均以 NUL 结尾，并在系统调用期间保持存活。
    let result =
        unsafe { MoveFileExW(source.as_ptr(), target.as_ptr(), REPLACE_AND_WRITE_THROUGH) };
    if result == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn test_directory(name: &str) -> PathBuf {
        let directory =
            std::env::temp_dir().join(format!("recordly-file-store-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    #[test]
    fn failed_replacement_preserves_existing_file() {
        let directory = test_directory("failure");
        let project_path = directory.join("project.recordly");
        fs::write(&project_path, "旧项目").unwrap();

        let result = save_atomically_with(&project_path, "新项目", |temporary, target| {
            assert_eq!(temporary.parent(), target.parent());
            Err(io::Error::other("注入的替换失败"))
        });

        assert!(result.is_err());
        assert_eq!(
            fs::read_to_string(&project_path).ok().as_deref(),
            Some("旧项目")
        );
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn successful_save_replaces_existing_file() {
        let directory = test_directory("success");
        let project_path = directory.join("project.recordly");
        fs::write(&project_path, "旧项目").unwrap();

        save_atomically(&project_path, "新项目").unwrap();

        assert_eq!(fs::read_to_string(&project_path).unwrap(), "新项目");
        fs::remove_dir_all(directory).unwrap();
    }
}
