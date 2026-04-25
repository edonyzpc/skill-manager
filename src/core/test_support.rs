use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

static ENV_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug)]
pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub fn new(label: &str) -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "skill-manager-{label}-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

pub fn write_skill(root: &Path, name: &str, body: &str) {
    let path = root.join(name);
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("SKILL.md"), body).unwrap();
}

pub struct TestHomeGuard {
    _lock: MutexGuard<'static, ()>,
    previous: Option<String>,
}

impl Drop for TestHomeGuard {
    fn drop(&mut self) {
        unsafe {
            if let Some(previous) = &self.previous {
                std::env::set_var("SKILL_MANAGER_HOME", previous);
            } else {
                std::env::remove_var("SKILL_MANAGER_HOME");
            }
        }
    }
}

pub fn use_test_home(path: PathBuf) -> TestHomeGuard {
    let lock = ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let previous = std::env::var("SKILL_MANAGER_HOME").ok();
    unsafe {
        std::env::set_var("SKILL_MANAGER_HOME", path);
    }
    TestHomeGuard {
        _lock: lock,
        previous,
    }
}
