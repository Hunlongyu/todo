use std::collections::HashSet;
use std::env;
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

pub const INBOX_ID: u64 = 1;
const SCHEMA_VERSION: u32 = 2;
const LAST_LIST_FILE: &str = "last-list.json";
static TEMP_NUMBER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub id: u64,
    pub title: String,
    pub list_id: u64,
    pub completed: bool,
    pub starred: bool,
}

impl Task {
    pub fn sort_key(&self) -> (bool, bool) {
        (self.completed, !self.starred)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TaskList {
    pub id: u64,
    pub name: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum View {
    Important,
    List(u64),
    Search(String),
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Data<T = Task> {
    version: u32,
    next_id: u64,
    lists: Vec<TaskList>,
    tasks: Vec<T>,
}

// Version 1 carried an optional day marker. Keep the old wire shape confined
// to loading so no new task can carry or serialize that field.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyTask {
    id: u64,
    title: String,
    list_id: u64,
    completed: bool,
    starred: bool,
    #[serde(rename = "my_day")]
    _removed_day: Option<String>,
}

impl Default for Data {
    fn default() -> Self {
        Self {
            version: SCHEMA_VERSION,
            next_id: INBOX_ID + 1,
            lists: vec![TaskList {
                id: INBOX_ID,
                name: "任务".into(),
            }],
            tasks: Vec::new(),
        }
    }
}

impl Data {
    fn decode(bytes: &[u8]) -> io::Result<Self> {
        #[derive(Deserialize)]
        struct Header {
            version: u32,
        }
        let invalid_json =
            |error| io::Error::new(ErrorKind::InvalidData, format!("无法解析任务文件，{error}"));
        let header: Header = serde_json::from_slice(bytes).map_err(invalid_json)?;
        let data: Self = match header.version {
            SCHEMA_VERSION => serde_json::from_slice(bytes).map_err(invalid_json)?,
            1 => {
                let old: Data<LegacyTask> = serde_json::from_slice(bytes).map_err(invalid_json)?;
                Self {
                    version: SCHEMA_VERSION,
                    next_id: old.next_id,
                    lists: old.lists,
                    tasks: old
                        .tasks
                        .into_iter()
                        .map(|task| Task {
                            id: task.id,
                            title: task.title,
                            list_id: task.list_id,
                            completed: task.completed,
                            starred: task.starred,
                        })
                        .collect(),
                }
            }
            _ => {
                return Err(io::Error::new(
                    ErrorKind::InvalidData,
                    "数据文件版本不受支持",
                ));
            }
        };
        data.validate()?;
        Ok(data)
    }

    fn validate(&self) -> io::Result<()> {
        let mut ids = HashSet::new();
        let mut list_ids = HashSet::new();
        for list in &self.lists {
            if list.id == 0
                || list.id >= self.next_id
                || !ids.insert(list.id)
                || list.name.trim().is_empty()
            {
                return Err(io::Error::new(
                    ErrorKind::InvalidData,
                    "数据文件中的列表无效",
                ));
            }
            list_ids.insert(list.id);
        }
        if !list_ids.contains(&INBOX_ID) {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                "数据文件缺少默认列表",
            ));
        }
        for task in &self.tasks {
            if task.id == 0
                || task.id >= self.next_id
                || !ids.insert(task.id)
                || !list_ids.contains(&task.list_id)
                || task.title.trim().is_empty()
            {
                return Err(io::Error::new(
                    ErrorKind::InvalidData,
                    "数据文件中的任务无效",
                ));
            }
        }
        Ok(())
    }

    fn next_id(&mut self) -> io::Result<u64> {
        let id = self.next_id;
        self.next_id = id
            .checked_add(1)
            .ok_or_else(|| io::Error::other("任务编号已用完"))?;
        Ok(id)
    }

    fn task_mut(&mut self, id: u64) -> io::Result<&mut Task> {
        self.tasks
            .iter_mut()
            .find(|task| task.id == id)
            .ok_or_else(|| io::Error::new(ErrorKind::NotFound, "找不到任务"))
    }

    fn list_index(&self, id: u64) -> io::Result<usize> {
        self.lists
            .iter()
            .position(|list| list.id == id)
            .ok_or_else(|| io::Error::new(ErrorKind::NotFound, "找不到列表"))
    }
}

pub struct DataDirectory {
    pub path: PathBuf,
    pub portable: bool,
}

impl DataDirectory {
    pub fn load_store(&self) -> io::Result<Store> {
        Store::load(&self.path).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("无法读取本地任务。\n{}\n\n{error}", self.path.display()),
            )
        })
    }
}

const PORTABLE_MARKER: &str = ".portable";

pub fn open_data_directory() -> io::Result<DataDirectory> {
    data_dir_for(&env::current_exe()?, |name| env::var_os(name))
}

fn prepare_directory(path: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(path)
        .and_then(|()| path.canonicalize())
        .map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("无法打开数据目录 {}：{error}", path.display()),
            )
        })
}

fn data_dir_for(
    executable: &Path,
    variable: impl Fn(&str) -> Option<OsString>,
) -> io::Result<DataDirectory> {
    directory_for_mode(executable, portable_enabled(executable)?, variable)
}

pub(crate) fn portable_enabled(executable: &Path) -> io::Result<bool> {
    let marker = executable.with_file_name(PORTABLE_MARKER);
    match fs::metadata(&marker) {
        Ok(metadata) => Ok(metadata.is_file()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(io::Error::new(
            error.kind(),
            format!("无法检查便携模式标记 {}：{error}", marker.display()),
        )),
    }
}

fn directory_for_mode(
    executable: &Path,
    portable: bool,
    variable: impl Fn(&str) -> Option<OsString>,
) -> io::Result<DataDirectory> {
    let path = if portable {
        executable.with_file_name("data")
    } else {
        ["TODO_DATA_DIR", "QINGTODO_DATA_DIR"]
            .into_iter()
            .filter_map(&variable)
            .find(|dir| !dir.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                variable("LOCALAPPDATA")
                    .filter(|dir| !dir.is_empty())
                    .map(|dir| PathBuf::from(dir).join("QingTodo"))
            })
            .ok_or_else(|| io::Error::new(ErrorKind::NotFound, "无法找到本机应用数据目录"))?
    };
    Ok(DataDirectory {
        path: prepare_directory(&path)?,
        portable,
    })
}

pub(crate) fn set_portable_mode(
    executable: &Path,
    enabled: bool,
    variable: impl Fn(&str) -> Option<OsString>,
) -> io::Result<()> {
    if portable_enabled(executable)? == enabled {
        return Ok(());
    }
    // Check that the next launch can open its tasks before committing the marker change.
    directory_for_mode(executable, enabled, variable)?.load_store()?;
    let marker = executable.with_file_name(PORTABLE_MARKER);
    let result = if enabled {
        fs::File::create_new(&marker).map(drop)
    } else {
        fs::remove_file(&marker)
    };
    match result {
        Ok(()) => Ok(()),
        Err(_) if portable_enabled(executable)? == enabled => Ok(()),
        Err(error) => Err(io::Error::new(
            error.kind(),
            format!("无法修改便携模式标记 {}：{error}", marker.display()),
        )),
    }
}

fn read_existing(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn required_text(text: &str) -> io::Result<String> {
    let text = text.trim();
    if text.is_empty() {
        return Err(io::Error::new(ErrorKind::InvalidInput, "名称不能为空"));
    }
    Ok(text.to_owned())
}

pub struct Store {
    path: PathBuf,
    data: Data,
    last_list: View,
    // Compare the actual bytes so a changed or damaged file is never silently overwritten.
    last_bytes: Option<Vec<u8>>,
}

impl Store {
    #[cfg(test)]
    pub fn open(dir: impl AsRef<Path>) -> io::Result<Self> {
        Self::load(&prepare_directory(dir.as_ref())?)
    }

    pub fn load(directory: &Path) -> io::Result<Self> {
        let path = directory.join("tasks.json");
        let last_bytes = read_existing(&path)?;
        let data = match &last_bytes {
            Some(bytes) => Data::decode(bytes)?,
            None => Data::default(),
        };
        let last_list = fs::read(path.with_file_name(LAST_LIST_FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .filter(|view| match view {
                View::List(id) => data.lists.iter().any(|list| list.id == *id),
                View::Important => true,
                View::Search(_) => false,
            })
            .unwrap_or(View::List(INBOX_ID));
        Ok(Self {
            path,
            data,
            last_list,
            last_bytes,
        })
    }

    pub fn last_list(&self) -> &View {
        &self.last_list
    }

    pub fn remember_list(&mut self, view: &View) -> io::Result<()> {
        if *view == self.last_list || matches!(view, View::Search(_)) {
            return Ok(());
        }
        let bytes = serde_json::to_vec(view)?;
        atomic_write(&self.path.with_file_name(LAST_LIST_FILE), &bytes, true)
            .map_err(|err| io::Error::new(err.kind(), format!("无法记住当前列表：{err}")))?;
        self.last_list = view.clone();
        Ok(())
    }

    pub fn tasks(&self) -> &[Task] {
        &self.data.tasks
    }

    pub fn lists(&self) -> &[TaskList] {
        &self.data.lists
    }

    pub fn list_name(&self, id: u64) -> &str {
        self.lists()
            .iter()
            .find(|list| list.id == id)
            .map_or("", |list| list.name.as_str())
    }

    fn matching<'a>(&'a self, view: &View) -> impl Iterator<Item = (usize, &'a Task)> {
        let query = match view {
            View::Search(query) => query.trim().to_lowercase(),
            _ => String::new(),
        };
        self.tasks()
            .iter()
            .enumerate()
            .filter(move |(_, task)| match view {
                View::Important => task.starred,
                View::List(id) => task.list_id == *id,
                View::Search(_) => task.title.to_lowercase().contains(&query),
            })
    }

    pub fn visible(&self, view: &View) -> Vec<&Task> {
        let mut tasks: Vec<_> = self.matching(view).map(|(_, task)| task).collect();
        // Keep the saved order within each group, including when a star is removed.
        tasks.sort_by_key(|task| task.sort_key());
        tasks
    }

    /// Move a task to the target's slot without shifting hidden rows in filtered views.
    pub fn reorder_task(&mut self, view: &View, id: u64, target: u64) -> io::Result<()> {
        let invalid = || io::Error::new(ErrorKind::InvalidInput, "只能在同一组任务中调整顺序");
        let group = self
            .tasks()
            .iter()
            .find(|t| t.id == id)
            .ok_or_else(invalid)?
            .sort_key();
        let slots: Vec<_> = self
            .matching(view)
            .filter_map(|(i, t)| (t.sort_key() == group).then_some(i))
            .collect();
        let position = |task| {
            slots
                .iter()
                .position(|&i| self.tasks()[i].id == task)
                .ok_or_else(invalid)
        };
        let (mut from, to) = (position(id)?, position(target)?);
        if from == to {
            return Ok(());
        }
        self.edit(|data| {
            while from != to {
                let next = if from < to { from + 1 } else { from - 1 };
                data.tasks.swap(slots[from], slots[next]);
                from = next;
            }
            Ok(())
        })
    }

    // Publish an edit to the UI only after the new file is safely in place.
    fn edit<T>(&mut self, apply: impl FnOnce(&mut Data) -> io::Result<T>) -> io::Result<T> {
        let mut next = self.data.clone();
        let result = apply(&mut next)?;
        if next != self.data {
            if read_existing(&self.path)? != self.last_bytes {
                return Err(io::Error::other(
                    "任务文件已在程序外更改，请重新打开应用以读取当前文件",
                ));
            }
            let bytes = serde_json::to_vec(&next).map_err(io::Error::other)?;
            atomic_write(&self.path, &bytes, self.last_bytes.is_some())?;
            self.last_bytes = Some(bytes);
            self.data = next;
        }
        Ok(result)
    }

    pub fn add_task(&mut self, title: &str, list_id: u64, starred: bool) -> io::Result<u64> {
        self.edit(|data| {
            data.list_index(list_id)?;
            let title = required_text(title)?;
            let id = data.next_id()?;
            data.tasks.push(Task {
                id,
                title,
                list_id,
                completed: false,
                starred,
            });
            Ok(id)
        })
    }

    pub fn rename_task(&mut self, id: u64, title: &str) -> io::Result<()> {
        self.edit(|data| {
            data.task_mut(id)?.title = required_text(title)?;
            Ok(())
        })
    }

    pub fn delete_task(&mut self, id: u64) -> io::Result<()> {
        self.edit(|data| {
            let index = data
                .tasks
                .iter()
                .position(|task| task.id == id)
                .ok_or_else(|| io::Error::new(ErrorKind::NotFound, "找不到任务"))?;
            data.tasks.remove(index);
            Ok(())
        })
    }

    pub fn set_completed(&mut self, id: u64, completed: bool) -> io::Result<()> {
        self.edit(|data| {
            data.task_mut(id)?.completed = completed;
            Ok(())
        })
    }

    pub fn set_starred(&mut self, id: u64, starred: bool) -> io::Result<()> {
        self.edit(|data| {
            data.task_mut(id)?.starred = starred;
            Ok(())
        })
    }

    pub fn move_task(&mut self, id: u64, list_id: u64) -> io::Result<()> {
        self.edit(|data| {
            data.list_index(list_id)?;
            data.task_mut(id)?.list_id = list_id;
            Ok(())
        })
    }

    pub fn add_list(&mut self, name: &str) -> io::Result<u64> {
        self.edit(|data| {
            let name = required_text(name)?;
            let id = data.next_id()?;
            data.lists.push(TaskList { id, name });
            Ok(id)
        })
    }

    pub fn rename_list(&mut self, id: u64, name: &str) -> io::Result<()> {
        self.edit(|data| {
            if id == INBOX_ID {
                return Err(io::Error::new(ErrorKind::InvalidInput, "默认列表不能改名"));
            }
            let index = data.list_index(id)?;
            data.lists[index].name = required_text(name)?;
            Ok(())
        })
    }

    pub fn delete_list(&mut self, id: u64) -> io::Result<()> {
        self.edit(|data| {
            if id == INBOX_ID {
                return Err(io::Error::new(ErrorKind::InvalidInput, "默认列表不能删除"));
            }
            let index = data.list_index(id)?;
            data.lists.remove(index);
            for task in &mut data.tasks {
                if task.list_id == id {
                    task.list_id = INBOX_ID;
                }
            }
            Ok(())
        })
    }
}

fn atomic_write(path: &Path, bytes: &[u8], replace: bool) -> io::Result<()> {
    let (temp, mut file) = loop {
        let number = TEMP_NUMBER.fetch_add(1, Ordering::Relaxed);
        let temp = path.with_file_name(format!(".tasks-{}-{number}.tmp", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&temp) {
            Ok(file) => break (temp, file),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    };
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let result = written.and_then(|()| publish_file(&temp, path, replace));
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

#[cfg(windows)]
fn publish_file(temp: &Path, path: &Path, replace: bool) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    };
    let native = |p: &Path| {
        p.as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<u16>>()
    };
    let source = native(temp);
    let dest = native(path);
    let flags = MOVEFILE_WRITE_THROUGH
        | if replace {
            MOVEFILE_REPLACE_EXISTING
        } else {
            0
        };
    // Both paths are sibling, NUL-terminated buffers and live until the call returns.
    if unsafe { MoveFileExW(source.as_ptr(), dest.as_ptr(), flags) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            let sequence = TEMP_NUMBER.fetch_add(1, Ordering::Relaxed);
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = env::temp_dir().join(format!(
                "todo-test-{}-{nonce}-{sequence}",
                std::process::id()
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn portable_tasks_and_list_selection_travel_with_the_executable() -> io::Result<()> {
        let scratch = Scratch::new();
        let folder = scratch.0.join("便携 待办");
        fs::create_dir(&folder)?;
        let executable = folder.join("todo.exe");
        let regular = scratch.0.join("custom");
        let host = |name: &str| (name == "TODO_DATA_DIR").then(|| regular.clone().into_os_string());
        let mut current = Store::open(&regular)?;
        current.add_task("留在本机", INBOX_ID, false)?;

        set_portable_mode(&executable, true, host)?;
        assert_eq!(fs::read(folder.join(".portable"))?, b"");
        current.add_task("切换待生效时添加", INBOX_ID, false)?;
        let portable = data_dir_for(&executable, host)?;
        assert!(portable.portable);
        assert_eq!(portable.path, folder.join("data").canonicalize()?);
        let mut store = Store::load(&portable.path)?;
        assert!(store.tasks().is_empty());
        store.add_task("随身携带", INBOX_ID, true)?;
        store.remember_list(&View::Important)?;
        drop(store);

        let moved = scratch.0.join("新位置");
        fs::rename(&folder, &moved)?;
        let executable = moved.join("todo.exe");
        let reopened = Store::load(&data_dir_for(&executable, |_| None)?.path)?;
        assert_eq!(reopened.tasks()[0].title, "随身携带");
        assert_eq!(reopened.last_list(), &View::Important);
        set_portable_mode(&executable, false, host)?;
        assert!(!moved.join(".portable").try_exists()?);
        let ordinary = data_dir_for(&executable, host)?;
        assert!(!ordinary.portable);
        let reopened = Store::load(&ordinary.path)?;
        assert_eq!(reopened.tasks(), current.tasks());
        assert_eq!(
            Store::load(&moved.join("data"))?.tasks()[0].title,
            "随身携带"
        );
        Ok(())
    }

    #[test]
    fn portable_setting_preserves_the_marker_when_the_destination_cannot_open() -> io::Result<()> {
        let scratch = Scratch::new();
        let exe = scratch.0.join("todo.exe");
        let marker = scratch.0.join(".portable");
        let portable = scratch.0.join("data");
        let regular = scratch.0.join("custom");
        let host = |name: &str| (name == "TODO_DATA_DIR").then(|| regular.clone().into_os_string());

        fs::write(&portable, b"keep")?;
        assert!(set_portable_mode(&exe, true, host).is_err());
        assert!(!marker.try_exists()?);
        assert_eq!(fs::read(&portable)?, b"keep");
        fs::remove_file(portable)?;

        fs::create_dir(&marker)?;
        assert!(set_portable_mode(&exe, true, host).is_err());
        assert!(marker.is_dir());
        fs::remove_dir(&marker)?;

        fs::write(&marker, b"existing marker")?;
        set_portable_mode(&exe, true, host)?;
        fs::create_dir(&regular)?;
        let tasks = regular.join("tasks.json");
        fs::write(&tasks, b"{")?;
        assert!(set_portable_mode(&exe, false, host).is_err());
        assert!(portable_enabled(&exe)?);
        assert_eq!(fs::read(marker)?, b"existing marker");
        assert_eq!(fs::read(tasks)?, b"{");
        Ok(())
    }

    #[test]
    fn ordinary_launch_preserves_data_directory_precedence() -> io::Result<()> {
        let scratch = Scratch::new();
        let executable = scratch.0.join("todo.exe");
        // Only a marker file enables portable mode.
        fs::create_dir(scratch.0.join(".portable"))?;
        let new = scratch.0.join("new");
        let old = scratch.0.join("old");
        let local = scratch.0.join("local");
        let empty = Path::new("");
        let resolve = |current: &Path, legacy: &Path, local: &Path| {
            data_dir_for(&executable, |name| match name {
                "TODO_DATA_DIR" => Some(current.into()),
                "QINGTODO_DATA_DIR" => Some(legacy.into()),
                "LOCALAPPDATA" => Some(local.into()),
                _ => None,
            })
            .map(|directory| directory.path)
        };
        assert_eq!(resolve(&new, &old, &local)?, new.canonicalize()?);
        assert_eq!(resolve(empty, &old, &local)?, old.canonicalize()?);
        assert_eq!(
            resolve(empty, empty, &local)?,
            local.join("QingTodo").canonicalize()?
        );
        assert_eq!(
            resolve(empty, empty, empty).unwrap_err().kind(),
            ErrorKind::NotFound
        );
        Ok(())
    }

    #[test]
    fn a_blocked_portable_directory_reports_its_path() -> io::Result<()> {
        let scratch = Scratch::new();
        fs::write(scratch.0.join(".portable"), [])?;
        let blocked = scratch.0.join("data");
        fs::write(&blocked, b"keep")?;
        let result = data_dir_for(&scratch.0.join("todo.exe"), |_| {
            panic!("used host settings")
        });
        let error = result.err().expect("data is already a file");
        assert!(error.to_string().contains(&*blocked.to_string_lossy()));
        assert_eq!(fs::read(blocked)?, b"keep");
        Ok(())
    }

    #[test]
    fn stale_or_unreadable_list_selection_falls_back_without_changing_tasks() {
        let scratch = Scratch::new();
        let mut store = Store::open(&scratch.0).unwrap();
        let list = store.add_list("量子").unwrap();
        store.remember_list(&View::List(list)).unwrap();
        store.add_task("保留的任务", list, false).unwrap();
        store.delete_list(list).unwrap();
        let tasks = fs::read(scratch.0.join("tasks.json")).unwrap();
        assert_eq!(
            Store::open(&scratch.0).unwrap().last_list(),
            &View::List(INBOX_ID)
        );

        fs::write(scratch.0.join(LAST_LIST_FILE), b"{").unwrap();
        let mut reopened = Store::open(&scratch.0).unwrap();
        assert_eq!(reopened.last_list(), &View::List(INBOX_ID));
        reopened.remember_list(&View::Important).unwrap();
        assert_eq!(
            Store::open(&scratch.0).unwrap().last_list(),
            &View::Important
        );
        assert_eq!(fs::read(scratch.0.join("tasks.json")).unwrap(), tasks);
    }

    #[test]
    fn unicode_tasks_and_views_survive_restart() {
        let scratch = Scratch::new();
        let mut store = Store::open(&scratch.0).unwrap();
        let list = store.add_list("读书 📚").unwrap();
        let id = store.add_task("  阅读 Rust 笔记 📝  ", list, true).unwrap();
        store.set_completed(id, true).unwrap();
        drop(store);

        let mut store = Store::open(&scratch.0).unwrap();
        assert_eq!(store.list_name(list), "读书 📚");
        assert_eq!(store.visible(&View::Important)[0].id, id);
        let found = store.visible(&View::Search("rust 笔记".into()));
        assert_eq!(found[0].title, "阅读 Rust 笔记 📝");
        assert!(found[0].completed);
        store.set_completed(id, false).unwrap();
        store.set_starred(id, false).unwrap();
        store.rename_task(id, "归还《围城》").unwrap();
        store.rename_list(list, "借阅").unwrap();
        store.move_task(id, INBOX_ID).unwrap();
        assert!(store.visible(&View::List(list)).is_empty());
        store.move_task(id, list).unwrap();
        store.delete_list(list).unwrap();

        let mut store = Store::open(&scratch.0).unwrap();
        let task = store.visible(&View::List(INBOX_ID))[0];
        assert_eq!(task.title, "归还《围城》");
        assert!(!task.completed);
        assert!(store.visible(&View::Important).is_empty());
        assert!(store.delete_list(INBOX_ID).is_err());
        store.delete_task(id).unwrap();
        assert!(Store::open(&scratch.0).unwrap().tasks().is_empty());
    }

    #[test]
    fn stars_sort_first_within_each_section_without_changing_saved_order() -> io::Result<()> {
        let scratch = Scratch::new();
        let mut store = Store::open(&scratch.0)?;
        let a = store.add_task("任务一", INBOX_ID, false)?;
        let b = store.add_task("任务二", INBOX_ID, false)?;
        let c = store.add_task("任务三", INBOX_ID, true)?;
        let d = store.add_task("任务四", INBOX_ID, true)?;
        let order = |store: &Store, view: View| {
            store
                .visible(&view)
                .iter()
                .map(|t| t.id)
                .collect::<Vec<_>>()
        };
        let list = View::List(INBOX_ID);
        assert_eq!(order(&store, list.clone()), [c, d, a, b]);
        store.set_completed(a, true)?;
        store.set_completed(c, true)?;
        assert_eq!(order(&store, list.clone()), [d, b, c, a]);
        assert_eq!(order(&store, View::Search("任务".into())), [d, b, c, a]);
        assert_eq!(order(&store, View::Important), [d, c]);
        store.set_starred(d, false)?;
        assert_eq!(order(&store, list), [b, d, c, a]);
        assert_eq!(
            store.tasks().iter().map(|t| t.id).collect::<Vec<_>>(),
            [a, b, c, d]
        );
        Ok(())
    }

    #[test]
    fn reorder_changes_only_visible_siblings_and_persists() -> io::Result<()> {
        let scratch = Scratch::new();
        let mut store = Store::open(&scratch.0)?;
        let other = store.add_list("工作")?;
        let a = store.add_task("预订车票", INBOX_ID, false)?;
        let hidden = store.add_task("取快递", INBOX_ID, false)?;
        let b = store.add_task("预订酒店", other, false)?;
        let star = store.add_task("预订航班", INBOX_ID, true)?;
        let done = store.add_task("预订晚餐", other, false)?;
        store.set_completed(done, true)?;
        let c = store.add_task("预订门票", INBOX_ID, false)?;
        let search = View::Search("预订".into());
        let before = store.tasks().to_vec();
        assert!(store.reorder_task(&search, a, hidden).is_err());
        assert!(store.reorder_task(&search, a, star).is_err());
        assert!(store.reorder_task(&search, a, done).is_err());
        assert!(store.reorder_task(&View::List(INBOX_ID), a, b).is_err());
        assert_eq!(store.tasks(), before);
        store.reorder_task(&search, a, c)?;
        let mut reopened = Store::open(&scratch.0)?;
        let ids: Vec<_> = reopened.tasks().iter().map(|task| task.id).collect();
        assert_eq!(ids, [b, hidden, c, star, done, a]);
        reopened.reorder_task(&search, a, b)?;
        assert_eq!(reopened.tasks(), before);
        Ok(())
    }

    #[test]
    fn version_one_is_upgraded_only_on_edit_and_preserves_task_data() {
        let scratch = Scratch::new();
        let path = scratch.0.join("tasks.json");
        let source = r#"{
            "version":1,"next_id":80,
            "lists":[{"id":6,"name":"收纳"},{"id":1,"name":"任务"}],
            "tasks":[
                {"id":65,"title":"修订 📝","list_id":6,"completed":true,"starred":true,"my_day":"2026-06-05"},
                {"id":3,"title":"归还图书","list_id":1,"completed":false,"starred":false,"my_day":null},
                {"id":12,"title":"清点物品","list_id":6,"completed":false,"starred":true}
            ]
        }"#;
        fs::write(&path, source).unwrap();
        let mut store = Store::open(&scratch.0).unwrap();
        assert_eq!(store.visible(&View::Important).len(), 2);
        store.rename_task(65, "修订 📝").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), source);

        assert_eq!(store.add_list("新列表").unwrap(), 80);
        let mut expected: serde_json::Value = serde_json::from_str(source).unwrap();
        expected["version"] = 2.into();
        expected["next_id"] = 81.into();
        expected["lists"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"id":80,"name":"新列表"}));
        for task in expected["tasks"].as_array_mut().unwrap() {
            task.as_object_mut().unwrap().remove("my_day");
        }
        let saved: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved, expected);
        let reopened = Store::open(&scratch.0).unwrap();
        assert_eq!(reopened.tasks(), store.tasks());
        assert_eq!(reopened.lists(), store.lists());
    }

    #[test]
    fn invalid_files_and_external_changes_are_preserved() {
        let scratch = Scratch::new();
        let mut store = Store::open(&scratch.0).unwrap();
        let id = store.add_task("原任务", INBOX_ID, false).unwrap();
        let path = store.path.clone();
        for invalid in [
            b"".as_slice(),
            b"{broken",
            br#"{"version":99,"next_id":2,"lists":[{"id":1,"name":"Inbox"}],"tasks":[]}"#,
            br#"{"version":1,"next_id":3,"lists":[{"id":1,"name":"Inbox"}],"tasks":[{"id":2,"title":"T","list_id":9,"completed":false,"starred":true}]}"#,
        ] {
            fs::write(&path, invalid).unwrap();
            assert!(
                matches!(Store::open(&scratch.0), Err(e) if e.kind() == ErrorKind::InvalidData)
            );
            assert!(store.rename_task(id, "新标题").is_err());
            assert_eq!(fs::read(&path).unwrap(), invalid);
            assert_eq!(store.tasks()[0].title, "原任务");
        }
    }

    #[cfg(windows)]
    #[test]
    fn failed_atomic_replacement_preserves_data_and_allows_retry() {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
        let scratch = Scratch::new();
        let mut store = Store::open(&scratch.0).unwrap();
        let id = store.add_task("原任务", INBOX_ID, false).unwrap();
        let previous = fs::read(&store.path).unwrap();
        let handle = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&store.path)
            .unwrap();
        assert!(store.set_completed(id, true).is_err());
        assert!(!store.tasks()[0].completed);
        assert_eq!(fs::read(&store.path).unwrap(), previous);
        assert_eq!(fs::read_dir(&scratch.0).unwrap().count(), 1);
        drop(handle);
        store.set_completed(id, true).unwrap();
        assert!(Store::open(&scratch.0).unwrap().tasks()[0].completed);
    }
}

#[cfg(not(windows))]
fn publish_file(temp: &Path, path: &Path, replace: bool) -> io::Result<()> {
    if replace {
        fs::rename(temp, path)
    } else {
        fs::hard_link(temp, path)?;
        let _ = fs::remove_file(temp);
        Ok(())
    }
}
