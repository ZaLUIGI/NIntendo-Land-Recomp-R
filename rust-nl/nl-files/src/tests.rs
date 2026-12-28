use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use nl_guest::Fault;
use nl_guest::testing::{BASE, Game};

use crate::error::{Error, FATAL, OK, STORAGE_FULL};
use crate::files::Files;
use crate::host::Roots;

const PATH: u32 = BASE;
const MODE: u32 = BASE + 0x400;
const HANDLE: u32 = BASE + 0x500;
const BUFFER: u32 = BASE + 0x600;
const CLIENT: u32 = BASE + 0x800;
const COMMAND: u32 = BASE + 0x900;
const ALL: u32 = u32::MAX;

struct Title {
    root: PathBuf,
    game: Game,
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
            game: Game::default(),
            files,
        };
        title.call("FSInit", &[]);
        title.call("FSInitCmdBlock", &[COMMAND]);
        assert_eq!(title.call("FSAddClient", &[CLIENT, ALL]), OK);
        assert_eq!(title.call("SAVEInit", &[]), OK);
        title
    }

    fn try_call(&mut self, symbol: &str, arguments: &[u32]) -> Result<i32, Fault> {
        self.game
            .call(&mut self.files, symbol, arguments)
            .map(|status| status as i32)
    }

    fn call(&mut self, symbol: &str, arguments: &[u32]) -> i32 {
        self.try_call(symbol, arguments).unwrap()
    }

    fn text(&mut self, address: u32, text: &str) {
        self.game.text(address, text);
    }

    fn word(&mut self, address: u32) -> u32 {
        self.game.word(address)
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

    fn buffer(&mut self, length: usize) -> &[u8] {
        self.game.bytes(BUFFER, length)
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
fn empty_and_dot_parts_of_a_path_are_skipped() {
    assert_eq!(Title::new().open("/vol/content//Common/./b.bin", "r"), OK);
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
    title.text(PATH, "/vol/content");
    assert_eq!(
        title.call("FSOpenDir", &[CLIENT, COMMAND, PATH, HANDLE, ALL]),
        OK
    );
    let handle = title.word(HANDLE);
    let next = [CLIENT, COMMAND, handle, BUFFER, ALL];
    assert_eq!(title.call("FSReadDir", &next), OK);
    assert_eq!(&title.buffer(0x6B)[0x64..], b"Common\0");
    assert_eq!(title.call("FSReadDir", &next), -2);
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
    assert_eq!(title.try_call("SAVEOpenFile", &open), Err(Fault));
    let handle = title.word(HANDLE);
    let write = [CLIENT, COMMAND, BUFFER, 1, 0x20000, handle, 0, ALL];
    assert_eq!(title.try_call("FSWriteFile", &write), Err(Fault));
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

#[test]
fn positioned_reads_shared_paths_and_save_removal() {
    let mut title = Title::new();
    assert_eq!(title.open("/vol/content/Common/b.bin", "r"), OK);
    let handle = title.word(HANDLE);
    title.game.gpr[1] = BASE + 0xF000;
    title.game.set_word(BASE + 0xF008, ALL);
    let read = [CLIENT, COMMAND, BUFFER, 1, 3, 2, handle, 0];
    assert_eq!(title.call("FSReadFileWithPos", &read), 3);
    assert_eq!(title.buffer(3), b"cde");

    fs::create_dir_all(title.root.join("save/slot-1")).unwrap();
    assert_eq!(title.open_save(1, "old.sav", "w"), OK);
    assert_eq!(title.write("x"), 1);
    title.text(PATH, "old.sav");
    assert_eq!(
        title.call("SAVERemove", &[CLIENT, COMMAND, 1, PATH, ALL]),
        OK
    );
    assert!(!title.root.join("save/slot-1/old.sav").exists());

    title.text(PATH, "a.bin");
    title.call(
        "SAVEGetSharedDataTitlePath",
        &[0x0005_001B, 0x1004_0300, PATH, BUFFER, 0x100],
    );
    assert_eq!(
        title.buffer(61),
        b"/vol/storage_mlc01/sys/title/0005001b/10040300/content/a.bin\0"
    );

    let db = "/vol/storage_mlc01/usr/save/00050010/1004a100/user/common/db/a.dat";
    assert_eq!(title.open(db, "r"), -6);
    assert_eq!(title.open(db, "w+"), OK);
    assert_eq!(title.open(db, "r"), OK);
    assert_eq!(title.open("/vol/storage_mlc01/sys/title/a.dat", "w"), -10);
    assert!(title.open("/vol/storage_mlc01/usr/save/../../a.dat", "w") < 0);
}

#[test]
fn handle_ownership_modes_and_lifecycle_errors() {
    let mut title = Title::new();
    let client_b = BASE + 0x1000;
    let cmd_b = BASE + 0x1400;
    title.call("FSInitCmdBlock", &[cmd_b]);
    assert_eq!(title.call("FSAddClient", &[client_b, ALL]), OK);
    assert_eq!(title.call("FSAddClient", &[CLIENT, ALL]), -4);
    assert_eq!(title.call("FSSetCmdPriority", &[COMMAND, 7]), OK);
    assert_eq!(title.call("FSGetVolumeState", &[CLIENT]), 1);

    assert_eq!(title.open("/vol/content/Common/b.bin", "r"), OK);
    let file = title.word(HANDLE);
    assert_eq!(
        title.call("FSGetStatFile", &[CLIENT, COMMAND, file, BUFFER, ALL]),
        OK
    );
    assert_eq!(title.word(BUFFER + 0x10), 6);
    assert_eq!(
        title.call("FSSetPosFile", &[CLIENT, COMMAND, file, 4, ALL]),
        OK
    );
    assert_eq!(title.read(4), 2);
    assert_eq!(
        title.call("FSCloseDir", &[CLIENT, COMMAND, file, ALL]),
        FATAL
    );
    assert_eq!(title.last_error(), -0x30027);
    assert_eq!(
        title.call("FSCloseFile", &[client_b, cmd_b, file, ALL]),
        FATAL
    );
    assert_eq!(title.call("FSGetLastError", &[client_b]), -0x30026);
    assert_eq!(title.call("FSDelClient", &[CLIENT, ALL]), OK);
    assert_eq!(
        title.call("FSCloseFile", &[CLIENT, COMMAND, file, ALL]),
        FATAL
    );
    assert_eq!(title.call("FSAddClient", &[CLIENT, ALL]), OK);
    assert_eq!(title.open("/vol/content/Common/b.bin", "r"), OK);
    let next_file = title.word(HANDLE);
    assert!(next_file > file);
    assert_eq!(
        title.call("FSCloseFile", &[CLIENT, COMMAND, next_file, ALL]),
        OK
    );

    assert_eq!(title.call("SAVEShutdown", &[]), OK);
    assert_eq!(title.call("SAVEInitSaveDir", &[6]), -6);
    assert_eq!(title.call("SAVEInit", &[]), OK);
    fs::create_dir_all(title.root.join("save/slot-7")).unwrap();
    assert_eq!(title.call("SAVEInitSaveDir", &[7]), OK);
    assert_eq!(title.call("SAVEFlushQuota", &[CLIENT, COMMAND, 7, ALL]), OK);
    for bad_mode in ["x", "bw", "br", "ba+"] {
        assert_eq!(title.open_save(7, "bad.bin", bad_mode), FATAL, "{bad_mode}");
    }
    assert_eq!(title.open_save(7, "/abs.bin", "w"), FATAL);

    title.call("FSShutdown", &[]);
    assert_eq!(title.call("FSGetVolumeState", &[CLIENT]), 11);
    assert_eq!(title.last_error(), -0x30001);

    // Absent save root reports not-found deterministically.
    title.files = Files::new(Roots::new(&title.root, None));
    title.call("FSInit", &[]);
    title.call("FSInitCmdBlock", &[COMMAND]);
    title.call("FSAddClient", &[CLIENT, ALL]);
    assert_eq!(title.call("SAVEInit", &[]), -6);
    assert_eq!(title.call("SAVEInitSaveDir", &[1]), -6);
    assert_eq!(title.open_save(1, "missing.bin", "w"), -6);
}
