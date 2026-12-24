use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::error::{Error, FATAL, Failure, OK, STORAGE_FULL};
use crate::files::{CALLS, Files};
use crate::guest::{Guest, Memory};
use crate::host::Roots;

const BASE: u32 = 0x1000_0000;
const PATH: u32 = BASE;
const MODE: u32 = BASE + 0x400;
const HANDLE: u32 = BASE + 0x500;
const BUFFER: u32 = BASE + 0x600;
const CLIENT: u32 = BASE + 0x800;
const COMMAND: u32 = BASE + 0x900;
const ALL: u32 = u32::MAX;

struct Ram(Vec<u8>);

impl Ram {
    fn range(&self, address: u32, length: usize) -> Result<std::ops::Range<usize>, Failure> {
        let start = address.checked_sub(BASE).ok_or(Failure::Fault)? as usize;
        let end = start + length;
        if end > self.0.len() {
            Err(Failure::Fault)
        } else {
            Ok(start..end)
        }
    }
}

impl Memory for Ram {
    fn read(&self, address: u32, bytes: &mut [u8]) -> Result<(), Failure> {
        bytes.copy_from_slice(&self.0[self.range(address, bytes.len())?]);
        Ok(())
    }

    fn write(&mut self, address: u32, bytes: &[u8]) -> Result<(), Failure> {
        let range = self.range(address, bytes.len())?;
        self.0[range].copy_from_slice(bytes);
        Ok(())
    }
}

struct Title {
    root: PathBuf,
    ram: Ram,
    files: Files,
}

impl Title {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("nl-files-{}-{number}", std::process::id()));
        fs::create_dir_all(root.join("content/Common")).unwrap();
        fs::create_dir_all(root.join("outside")).unwrap();
        fs::write(root.join("content/Common/b.bin"), "abcdef").unwrap();
        fs::write(root.join("content/Common/a.bin"), "a").unwrap();
        fs::write(root.join("outside/secret.bin"), "secret").unwrap();
        let files = Files::new(Roots::new(&root, Some(&root.join("save"))));
        let mut title = Self {
            root,
            ram: Ram(vec![0; 0x1000]),
            files,
        };
        title.call("FSInit", &[]);
        title.call("FSInitCmdBlock", &[COMMAND]);
        assert_eq!(title.call("FSAddClient", &[CLIENT, ALL]), OK);
        assert_eq!(title.call("SAVEInit", &[]), OK);
        title
    }

    fn try_call(&mut self, symbol: &str, arguments: &[u32]) -> Result<i32, Failure> {
        let call = CALLS.iter().find(|call| call.symbol == symbol).unwrap();
        let mut gpr = [0; 32];
        gpr[3..3 + arguments.len()].copy_from_slice(arguments);
        self.files.run(
            call,
            &mut Guest {
                gpr,
                memory: &mut self.ram,
            },
        )
    }

    fn call(&mut self, symbol: &str, arguments: &[u32]) -> i32 {
        self.try_call(symbol, arguments).unwrap()
    }

    fn text(&mut self, address: u32, text: &str) {
        self.ram.write(address, text.as_bytes()).unwrap();
        self.ram.write(address + text.len() as u32, &[0]).unwrap();
    }

    fn word(&self, address: u32) -> u32 {
        let mut bytes = [0; 4];
        self.ram.read(address, &mut bytes).unwrap();
        u32::from_be_bytes(bytes)
    }

    fn open(&mut self, path: &str, mode: &str) -> i32 {
        self.text(PATH, path);
        self.text(MODE, mode);
        self.call("FSOpenFile", &[CLIENT, COMMAND, PATH, MODE, HANDLE, ALL])
    }

    fn open_save(&mut self, slot: u32, path: &str, mode: &str) -> i32 {
        self.text(PATH, path);
        self.text(MODE, mode);
        self.call(
            "SAVEOpenFile",
            &[CLIENT, COMMAND, slot, PATH, MODE, HANDLE, ALL],
        )
    }

    fn read(&mut self, count: u32) -> i32 {
        let handle = self.word(HANDLE);
        self.call(
            "FSReadFile",
            &[CLIENT, COMMAND, BUFFER, 1, count, handle, 0, ALL],
        )
    }

    fn write(&mut self, text: &str) -> i32 {
        self.text(BUFFER, text);
        let (handle, length) = (self.word(HANDLE), text.len() as u32);
        self.call(
            "FSWriteFile",
            &[CLIENT, COMMAND, BUFFER, 1, length, handle, 0, ALL],
        )
    }

    fn last_error(&mut self) -> i32 {
        self.call("FSGetLastError", &[CLIENT])
    }

    fn buffer(&self, length: usize) -> &[u8] {
        &self.ram.0[self.ram.range(BUFFER, length).unwrap()]
    }
}

impl Drop for Title {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn a_file_is_read_in_order_up_to_its_end() {
    let mut title = Title::new();
    assert_eq!(title.open("/vol/content/Common/b.bin", "r"), OK);
    assert_eq!(title.read(4), 4);
    assert_eq!(title.buffer(4), b"abcd");
    assert_eq!(title.read(4), 2);
    assert_eq!(title.read(4), 0);
    assert_eq!(title.last_error(), Error::EndOfFile as i32);
}

#[test]
fn names_match_in_any_case() {
    assert_eq!(Title::new().open("/vol/content/COMMON/B.BIN", "rb"), OK);
}

#[test]
fn content_is_read_only() {
    let mut title = Title::new();
    assert_eq!(title.open("/vol/content/Common/b.bin", "r+"), -10);
    assert_eq!(title.last_error(), Error::Permission as i32);
}

#[test]
fn paths_cannot_leave_the_title() {
    let mut title = Title::new();
    for path in [
        "/vol/content/../outside/secret.bin",
        "/vol/content/Common/../../outside/secret.bin",
        "/vol/content/C:/secret.bin",
        "/vol/content/\\secret.bin",
        "/vol/contents/Common/b.bin",
        "/etc/passwd",
    ] {
        assert_eq!(title.open(path, "r"), FATAL, "{path}");
        assert_eq!(title.last_error(), Error::InvalidPath as i32, "{path}");
    }
}

/// Links a folder without the rights a symbolic link needs on Windows.
fn link_folder(link: &Path, target: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    #[cfg(windows)]
    {
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([link, target])
            .output()
            .unwrap();
        assert!(made.status.success());
    }
}

#[test]
fn a_linked_folder_is_refused_and_not_listed() {
    let mut title = Title::new();
    link_folder(
        &title.root.join("content").join("link"),
        &title.root.join("outside"),
    );
    assert_eq!(title.open("/vol/content/link/secret.bin", "r"), FATAL);
    assert_eq!(title.last_error(), Error::InvalidPath as i32);
    let roots = title.files.roots();
    let content = roots.content("/vol/content", false).unwrap();
    let names: Vec<_> = roots
        .list(&content)
        .unwrap()
        .into_iter()
        .map(|entry| entry.name)
        .collect();
    assert_eq!(names, ["Common"]);
}

#[test]
fn a_linked_file_outside_the_title_is_refused() {
    let mut title = Title::new();
    let target = title.root.join("outside/secret.bin");
    let link = title.root.join("content/escape.bin");
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    // Windows only lets some users make this link.
    #[cfg(windows)]
    if std::os::windows::fs::symlink_file(target, link).is_err() {
        return;
    }
    assert_eq!(title.open("/vol/content/escape.bin", "r"), FATAL);
    assert_eq!(title.last_error(), Error::InvalidPath as i32);
}

#[test]
fn a_linked_save_slot_is_refused() {
    let mut title = Title::new();
    link_folder(
        &title.root.join("save").join("slot-2"),
        &title.root.join("outside"),
    );
    assert_eq!(title.open_save(2, "secret.bin", "r"), FATAL);
    assert_eq!(title.last_error(), Error::InvalidPath as i32);
}

#[test]
fn a_save_folder_that_cannot_be_made_is_reported_as_full() {
    let mut title = Title::new();
    let blocked = title.root.join("blocked");
    fs::write(&blocked, "").unwrap();
    title.files = Files::new(Roots::new(&title.root, Some(&blocked)));
    assert_eq!(title.call("SAVEInit", &[]), OK);
    assert_eq!(title.call("SAVEInitSaveDir", &[3]), STORAGE_FULL);
}

#[test]
fn a_save_is_written_and_read_back() {
    let mut title = Title::new();
    assert_eq!(title.open_save(255, "best.dat", "w"), OK);
    assert_eq!(title.write("seventy"), 7);
    assert_eq!(title.open_save(255, "best.dat", "a"), OK);
    assert_eq!(title.write("!"), 1);
    assert_eq!(title.open_save(255, "best.dat", "r"), OK);
    assert_eq!(title.read(20), 8);
    assert_eq!(title.buffer(8), b"seventy!");
}

#[test]
fn a_bad_address_leaves_a_save_as_it_was() {
    let mut title = Title::new();
    assert_eq!(title.open_save(255, "best.dat", "w"), OK);
    assert_eq!(title.write("seventy"), 7);
    title.text(MODE, "w");
    let open = [CLIENT, COMMAND, 255, PATH, MODE, 4, ALL];
    assert_eq!(title.try_call("SAVEOpenFile", &open), Err(Failure::Fault));
    let handle = title.word(HANDLE);
    let write = [CLIENT, COMMAND, BUFFER, 1, 0x4000, handle, 0, ALL];
    assert_eq!(title.try_call("FSWriteFile", &write), Err(Failure::Fault));
    assert_eq!(
        fs::read(title.root.join("save/slot-255/best.dat")).unwrap(),
        b"seventy"
    );
}

#[test]
fn a_folder_lists_its_files_by_name() {
    let mut title = Title::new();
    title.text(PATH, "/vol/content/Common");
    assert_eq!(
        title.call("FSOpenDir", &[CLIENT, COMMAND, PATH, HANDLE, ALL]),
        OK
    );
    let handle = title.word(HANDLE);
    let next = [CLIENT, COMMAND, handle, BUFFER, ALL];
    for (name, size) in [(b"a.bin\0", 1), (b"b.bin\0", 6)] {
        assert_eq!(title.call("FSReadDir", &next), OK);
        assert_eq!(title.word(BUFFER + 0x10), size);
        assert_eq!(&title.buffer(0x6A)[0x64..], name);
    }
    assert_eq!(title.call("FSReadDir", &next), -2);
}

#[test]
fn relative_paths_start_in_the_current_folder() {
    let mut title = Title::new();
    title.text(PATH, "Common/");
    assert_eq!(title.call("FSChangeDir", &[CLIENT, COMMAND, PATH, ALL]), OK);
    assert_eq!(title.open("b.bin", "r"), OK);
    assert_eq!(
        title.call("FSGetCwd", &[CLIENT, COMMAND, BUFFER, 64, ALL]),
        OK
    );
    assert_eq!(title.buffer(21), b"/vol/content/Common/\0");
}

#[test]
fn an_error_the_title_does_not_handle_is_fatal() {
    let mut title = Title::new();
    title.text(PATH, "/vol/content/none");
    let stat = |mask| [CLIENT, COMMAND, PATH, BUFFER, mask];
    assert_eq!(title.call("FSGetStat", &stat(ALL)), -6);
    assert_eq!(title.call("FSGetStat", &stat(0)), FATAL);
}
