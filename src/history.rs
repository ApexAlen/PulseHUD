use super::*;
use std::{
    ffi::{c_void, CStr, CString},
    fs,
    path::{Path, PathBuf},
};
type Ptr = *mut c_void;
#[link(name = "winsqlite3", kind = "raw-dylib")]
extern "C" {
    fn sqlite3_open16(filename: *const u16, db: *mut Ptr) -> i32;
    fn sqlite3_close(db: Ptr) -> i32;
    fn sqlite3_prepare_v2(
        db: Ptr,
        sql: *const i8,
        n: i32,
        out: *mut Ptr,
        tail: *mut *const i8,
    ) -> i32;
    fn sqlite3_step(s: Ptr) -> i32;
    fn sqlite3_bind_text(s: Ptr, k: i32, v: *const i8, n: i32, free: Ptr) -> i32;
    fn sqlite3_column_text(s: Ptr, k: i32) -> *const i8;
    fn sqlite3_finalize(s: Ptr) -> i32;
}
struct Db(Ptr);
impl Drop for Db {
    fn drop(&mut self) {
        unsafe {
            sqlite3_close(self.0);
        }
    }
}
struct Statement(Ptr);
impl Drop for Statement {
    fn drop(&mut self) {
        unsafe {
            sqlite3_finalize(self.0);
        }
    }
}
type Res<T> = Result<T, ()>;
impl Db {
    fn run(&self, sql: &str, arg: Option<&str>) -> Res<Vec<String>> {
        unsafe {
            let sql = CString::new(sql).map_err(|_| ())?;
            let mut p = null_mut();
            if sqlite3_prepare_v2(self.0, sql.as_ptr(), -1, &mut p, null_mut()) != 0 || p.is_null()
            {
                return Err(());
            }
            let s = Statement(p);
            if let Some(v) = arg {
                if sqlite3_bind_text(s.0, 1, v.as_ptr().cast(), v.len() as i32, null_mut()) != 0 {
                    return Err(());
                }
            }
            let mut rows = vec![];
            loop {
                match sqlite3_step(s.0) {
                    101 => return Ok(rows),
                    100 => {
                        let ptr = sqlite3_column_text(s.0, 0);
                        if ptr.is_null() {
                            return Err(());
                        }
                        rows.push(CStr::from_ptr(ptr).to_str().map_err(|_| ())?.to_string());
                    }
                    _ => return Err(()),
                }
            }
        }
    }
    fn exec(&self, sql: &str) -> Res<()> {
        self.run(sql, None).map(|_| ())
    }
    fn transaction(&self, action: impl FnOnce() -> Res<()>) -> Res<()> {
        self.exec("BEGIN IMMEDIATE")?;
        let r = action().and_then(|_| self.exec("COMMIT"));
        if r.is_err() {
            let _ = self.exec("ROLLBACK");
        }
        r
    }
    fn count(&self) -> Res<usize> {
        self.run("SELECT COUNT(*) FROM sessions", None)?
            .first()
            .ok_or(())?
            .parse()
            .map_err(|_| ())
    }
    fn insert(&self, row: &str) -> Res<()> {
        if !valid(row) {
            return Err(());
        }
        self.run("INSERT INTO sessions(report) VALUES(?1)", Some(row))
            .map(|_| ())
    }
    fn open(dir: &Path, legacy: &Path) -> Res<Self> {
        use std::os::windows::ffi::OsStrExt;
        fs::create_dir_all(dir).map_err(|_| ())?;
        let file = dir.join("history.sqlite3");
        let path: Vec<_> = file.as_os_str().encode_wide().chain([0]).collect();
        let mut p = null_mut();
        let rc = unsafe { sqlite3_open16(path.as_ptr(), &mut p) };
        let db = Self(p);
        if rc != 0 {
            return Err(());
        }
        db.exec("PRAGMA trusted_schema=OFF")?;
        db.exec("PRAGMA cache_size=-512")?;
        db.exec("PRAGMA secure_delete=ON")?;
        let ver = db.run("PRAGMA user_version", None)?;
        if ver == ["0"] {
            db.transaction(|| {
                db.exec("CREATE TABLE sessions(id INTEGER PRIMARY KEY,report TEXT NOT NULL)")?;
                let local = dir.join("sessions.tsv");
                let source = if local.try_exists().map_err(|_| ())? {
                    &local
                } else {
                    legacy
                };
                if source.try_exists().map_err(|_| ())? {
                    let old = fs::read_to_string(source).map_err(|_| ())?;
                    for line in old
                        .trim_start_matches('\u{feff}')
                        .lines()
                        .rev()
                        .filter(|s| !s.is_empty())
                    {
                        db.insert(line)?;
                    }
                }
                db.exec("PRAGMA user_version=1")
            })?;
        } else if ver != ["1"] {
            return Err(());
        }
        Ok(db)
    }
}
fn valid(row: &str) -> bool {
    row.len() < 32768 && !row.contains(['\r', '\n', '\0']) && row.split('\t').count() == 13
}
#[derive(Default)]
pub struct History {
    db: Option<Db>,
    dir: PathBuf,
    legacy: PathBuf,
    unsaved: Vec<String>,
    stored: usize,
    pub index: usize,
    pub page: usize,
    pub managing: bool,
    pub failed: bool,
}
impl History {
    pub fn load() -> Self {
        #[cfg(test)]
        let dir = PathBuf::from("target/test-records-v3");
        #[cfg(not(test))]
        let dir = std::env::current_exe()
            .expect("exe")
            .with_file_name("Records");
        Self::open(&dir, &Config::path("sessions.tsv"))
    }
    fn open(dir: &Path, legacy: &Path) -> Self {
        let mut h = Self {
            dir: dir.to_owned(),
            legacy: legacy.to_owned(),
            ..Self::default()
        };
        h.save();
        h
    }
    pub fn len(&self) -> usize {
        self.stored + self.unsaved.len()
    }
    pub fn rows(&self, offset: usize, n: usize) -> Vec<String> {
        let mut out: Vec<_> = self
            .unsaved
            .iter()
            .rev()
            .skip(offset)
            .take(n)
            .cloned()
            .collect();
        if let Some(db) = &self.db {
            if out.len() < n {
                let sql = format!(
                    "SELECT report FROM sessions ORDER BY id DESC LIMIT {} OFFSET {}",
                    n - out.len(),
                    offset.saturating_sub(self.unsaved.len())
                );
                if let Ok(rows) = db.run(&sql, None) {
                    out.extend(
                        rows.into_iter()
                            .map(|s| if valid(&s) { s } else { String::new() }),
                    );
                }
            }
        }
        out
    }
    pub fn save(&mut self) -> bool {
        let r = (|| -> Res<()> {
            if self.db.is_none() {
                self.db = Some(Db::open(&self.dir, &self.legacy)?);
            }
            let db = self.db.as_ref().ok_or(())?;
            if !self.unsaved.is_empty() {
                db.transaction(|| {
                    for s in &self.unsaved {
                        db.insert(s)?;
                    }
                    Ok(())
                })?;
                self.unsaved.clear();
            }
            self.stored = db.count()?;
            Ok(())
        })();
        self.failed = r.is_err();
        !self.failed
    }
    pub fn add(&mut self, row: String) {
        self.unsaved.push(row);
        self.index = 0;
        self.page = 0;
        self.managing = false;
        self.save();
    }
    pub fn delete(&mut self, at: Option<usize>) -> bool {
        if at.is_some_and(|i| i >= self.len()) {
            return false;
        }
        if !self.save() {
            return false;
        }
        let Some(db) = &self.db else { return false };
        let sql=at.map_or_else(||"DELETE FROM sessions".into(),|i|format!("DELETE FROM sessions WHERE id=(SELECT id FROM sessions ORDER BY id DESC LIMIT 1 OFFSET {i})"));
        if db.exec(&sql).is_err() {
            self.failed = true;
            return false;
        }
        self.stored = if at.is_some() {
            self.stored.saturating_sub(1)
        } else {
            0
        };
        if at.is_some_and(|i| i < self.index) {
            self.index -= 1;
        }
        self.index = self.index.min(self.len().saturating_sub(1));
        self.page = self.page.min(self.len().saturating_sub(1) / 8);
        true
    }
}
#[test]
fn history_lifetime() {
    let dir = PathBuf::from(format!(
        "target/history3-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&dir).unwrap();
    let old = dir.join("sessions.tsv");
    let row = |i| report::Stats::default().finish(&format!("game{i}.exe"), i);
    fs::write(&old, "damaged").unwrap();
    assert!(History::open(&dir, &old).failed);
    fs::write(&old, row(0)).unwrap();
    let load = || History::open(&dir, &old);
    let mut h = load();
    for i in 1..=42 {
        h.add(row(i));
    }
    drop(h);
    let mut h = load();
    assert_eq!(h.len(), 43);
    assert_eq!(h.rows(8, 8).len(), 8);
    assert!(h.rows(42, 1)[0].starts_with("game0.exe"));
    assert!(h.delete(Some(1)));
    assert_eq!(load().len(), 42);
    assert!(h.delete(None));
    assert_eq!(load().len(), 0);
    assert!(old.exists());
}
