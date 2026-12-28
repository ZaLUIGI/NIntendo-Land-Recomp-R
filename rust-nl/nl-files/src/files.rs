use std::collections::{HashMap, HashSet};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};

use nl_guest::{Fault, Guest, Library, Name};

use crate::error::{Error, FATAL, Failure, NOT_FOUND, OK, STORAGE_FULL};
use crate::host::{self, Entry, Resolved, Roots};

const PATH_LIMIT: u32 = 0x27F;
const MODE_LIMIT: u32 = 0x10;
const STAT_SIZE: usize = 0x64;
const DIRECTORY_ENTRY_SIZE: usize = 0x164;
const NAME_LIMIT: usize = 255;
const CHUNK: usize = 0x10000;
const STACK_ARGUMENT: u32 = 8;
const DEFAULT_FOLDER: &str = "/vol/content";
const SHARED_SAVE_MOUNT: &str = "/vol/storage_mlc01/usr/save";
const SHARED_SAVE_SLOT: u8 = 0xFF;
const VOLUME_READY: i32 = 1;
const VOLUME_ERROR: i32 = 11;

type Plain = fn(&mut Files, &mut Guest) -> Result<i32, Failure>;

/// Where a call finds the errors its title handles.
#[derive(Clone, Copy)]
enum Mask {
    Register(usize),
    Stack,
}

#[derive(Clone, Copy)]
enum Action {
    Plain(Plain),
    /// Takes a client and a command block, and records its error.
    Command(Mask, Plain),
}

struct Call {
    module: &'static str,
    symbol: &'static str,
    action: Action,
}

const fn plain(module: &'static str, symbol: &'static str, run: Plain) -> Call {
    Call {
        module,
        symbol,
        action: Action::Plain(run),
    }
}

const fn command(module: &'static str, symbol: &'static str, mask: usize, run: Plain) -> Call {
    Call {
        module,
        symbol,
        action: Action::Command(Mask::Register(mask), run),
    }
}

static CALLS: &[Call] = &[
    plain("coreinit", "FSInit", Files::init),
    plain("coreinit", "FSShutdown", Files::shutdown),
    plain("coreinit", "FSAddClient", Files::add_client),
    plain("coreinit", "FSAddClientEx", Files::add_client_ex),
    plain("coreinit", "FSDelClient", Files::delete_client),
    plain("coreinit", "FSInitCmdBlock", Files::init_command),
    plain("coreinit", "FSSetCmdPriority", Files::set_command_priority),
    plain("coreinit", "FSSetStateChangeNotification", |_, _| Ok(OK)),
    plain("coreinit", "FSGetLastError", Files::last_error),
    plain("coreinit", "FSGetLastErrorCodeForViewer", Files::last_error),
    plain("coreinit", "FSGetVolumeState", Files::volume_state),
    command("coreinit", "FSGetCwd", 7, Files::current_folder),
    command("coreinit", "FSChangeDir", 6, Files::change_folder),
    command("coreinit", "FSGetStat", 7, Files::content_stat),
    command("coreinit", "FSOpenFile", 8, Files::open_content),
    command("coreinit", "FSCloseFile", 6, Files::close_file),
    command("coreinit", "FSGetStatFile", 7, Files::file_stat),
    command("coreinit", "FSReadFile", 10, Files::read_next),
    Call {
        module: "coreinit",
        symbol: "FSReadFileWithPos",
        action: Action::Command(Mask::Stack, Files::read_at),
    },
    command("coreinit", "FSWriteFile", 10, Files::write),
    command("coreinit", "FSSetPosFile", 7, Files::set_position),
    command("coreinit", "FSOpenDir", 7, Files::open_content_folder),
    command("coreinit", "FSReadDir", 7, Files::read_folder),
    command("coreinit", "FSCloseDir", 6, Files::close_folder),
    plain("nn_save", "SAVEInit", Files::init_saves),
    plain("nn_save", "SAVEShutdown", Files::shutdown_saves),
    plain("nn_save", "SAVEInitSaveDir", Files::init_save_slot),
    command("nn_save", "SAVEFlushQuota", 6, Files::flush_saves),
    command("nn_save", "SAVEGetStat", 8, Files::save_stat),
    command("nn_save", "SAVEOpenFile", 9, Files::open_save),
    command("nn_save", "SAVEOpenDir", 8, Files::open_save_folder),
    command("nn_save", "SAVEMakeDir", 7, Files::make_save_dir),
    command(
        "nn_save",
        "SAVEChangeGroupAndOthersMode",
        8,
        Files::change_save_mode,
    ),
    command("nn_save", "SAVERemove", 7, Files::remove_save),
    plain("nn_save", "SAVEGetSharedDataTitlePath", |_, guest| {
        shared_path(guest, "/vol/storage_mlc01/sys/title/", "content/")
    }),
    plain("nn_save", "SAVEGetSharedSaveDataPath", |_, guest| {
        shared_path(guest, "/vol/storage_mlc01/usr/save/", "user/common/")
    }),
];

#[derive(Clone, Copy)]
struct Mode {
    read: bool,
    write: bool,
    truncate: bool,
    append: bool,
}

impl Mode {
    fn parse(mode: &str) -> Option<Self> {
        let (read, write, truncate, append) = match mode.strip_suffix('b').unwrap_or(mode) {
            "r" => (true, false, false, false),
            "r+" => (true, true, false, false),
            "w" => (false, true, true, false),
            "w+" => (true, true, true, false),
            "a" => (false, true, false, true),
            "a+" => (true, true, false, true),
            _ => return None,
        };
        Some(Self {
            read,
            write,
            truncate,
            append,
        })
    }

    fn creates(self) -> bool {
        self.truncate || self.append
    }

    fn open(self, target: &Resolved) -> io::Result<File> {
        let mut options = OpenOptions::new();
        options.read(self.read).create(self.creates());
        if self.append {
            options.append(true);
        } else {
            options.write(self.write).truncate(self.truncate);
        }
        options.open(&target.path)
    }
}

struct OpenFile {
    client: u32,
    target: Resolved,
    file: File,
    position: u64,
    mode: Mode,
}

struct OpenFolder {
    client: u32,
    entries: std::vec::IntoIter<Entry>,
}

struct Client {
    last_error: i32,
    folder: String,
}

pub struct Files {
    roots: Roots,
    ready: bool,
    saves_ready: bool,
    last_handle: u32,
    clients: HashMap<u32, Client>,
    commands: HashSet<u32>,
    files: HashMap<u32, OpenFile>,
    folders: HashMap<u32, OpenFolder>,
}

impl Files {
    pub fn new(roots: Roots) -> Self {
        Self {
            roots,
            ready: false,
            saves_ready: false,
            last_handle: 0,
            clients: HashMap::new(),
            commands: HashSet::new(),
            files: HashMap::new(),
            folders: HashMap::new(),
        }
    }

    fn run(&mut self, action: Action, guest: &mut Guest) -> Result<i32, Fault> {
        match action {
            Action::Plain(run) => match run(self, guest) {
                Err(Failure::Error(_)) => Ok(FATAL),
                Err(Failure::Fault(fault)) => Err(fault),
                Ok(status) => Ok(status),
            },
            Action::Command(mask, run) => self.run_command(mask, run, guest),
        }
    }

    fn run_command(&mut self, mask: Mask, run: Plain, guest: &mut Guest) -> Result<i32, Fault> {
        let client = guest.gpr[3];
        let mask = match mask {
            Mask::Register(register) => guest.gpr[register],
            Mask::Stack => guest.read_word(guest.gpr[1].wrapping_add(STACK_ARGUMENT))?,
        };
        if !self.clients.contains_key(&client) {
            return Ok(FATAL);
        }
        let result = if self.commands.contains(&guest.gpr[4]) {
            run(self, guest)
        } else {
            Err(Error::InvalidParam.into())
        };
        let (error, status) = match result {
            Ok(status) => (OK, status),
            Err(Failure::Error(error)) => (error as i32, error.status(mask)),
            Err(Failure::Fault(fault)) => return Err(fault),
        };
        if let Some(client) = self.clients.get_mut(&client) {
            client.last_error = error;
        }
        Ok(status)
    }

    fn init(&mut self, _: &mut Guest) -> Result<i32, Failure> {
        self.ready = true;
        Ok(OK)
    }

    fn shutdown(&mut self, _: &mut Guest) -> Result<i32, Failure> {
        self.files.clear();
        self.folders.clear();
        self.clients.clear();
        self.commands.clear();
        self.ready = false;
        self.saves_ready = false;
        Ok(OK)
    }

    fn add_client(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        self.register_client(guest.gpr[3], guest.gpr[4])
    }

    fn add_client_ex(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        self.register_client(guest.gpr[3], guest.gpr[5])
    }

    fn register_client(&mut self, client: u32, mask: u32) -> Result<i32, Failure> {
        if !self.ready || client == 0 {
            return Ok(FATAL);
        }
        if let Some(known) = self.clients.get_mut(&client) {
            known.last_error = Error::AlreadyOpen as i32;
            return Ok(Error::AlreadyOpen.status(mask));
        }
        let folder = DEFAULT_FOLDER.to_owned();
        self.clients.insert(
            client,
            Client {
                last_error: OK,
                folder,
            },
        );
        Ok(OK)
    }

    fn delete_client(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        let client = guest.gpr[3];
        if self.clients.remove(&client).is_none() {
            return Ok(FATAL);
        }
        self.files.retain(|_, file| file.client != client);
        self.folders.retain(|_, folder| folder.client != client);
        Ok(OK)
    }

    fn init_command(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        if self.ready && guest.gpr[3] != 0 {
            self.commands.insert(guest.gpr[3]);
        }
        Ok(OK)
    }

    /// Calls finish at once, so there is no order to change.
    fn set_command_priority(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        Ok(if self.commands.contains(&guest.gpr[3]) {
            OK
        } else {
            FATAL
        })
    }

    fn last_error(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        if !self.ready {
            return Ok(Error::NotInit as i32);
        }
        let client = self.clients.get(&guest.gpr[3]);
        Ok(client.map_or(Error::InvalidClient as i32, |client| client.last_error))
    }

    fn volume_state(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        let known = self.clients.contains_key(&guest.gpr[3]);
        Ok(if known { VOLUME_READY } else { VOLUME_ERROR })
    }

    fn folder_of(&self, client: u32) -> &str {
        self.clients
            .get(&client)
            .map_or(DEFAULT_FOLDER, |client| &client.folder)
    }

    fn absolute(&self, client: u32, path: String) -> String {
        if path.is_empty() || path.starts_with('/') {
            return path;
        }
        format!("{}/{path}", self.folder_of(client))
    }

    fn current_folder(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        // Titles append file names to the result as it is.
        let folder = format!("{}/\0", self.folder_of(guest.gpr[3]));
        let (buffer, size) = (guest.gpr[5], guest.gpr[6]);
        if buffer == 0 || (size as usize) < folder.len() {
            return Err(Error::InvalidBuffer.into());
        }
        guest.memory.write(buffer, folder.as_bytes())?;
        Ok(OK)
    }

    fn change_folder(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        let path = self.absolute(guest.gpr[3], path_argument(guest, 5)?);
        if !self.roots.content(&path, false)?.path.is_dir() {
            return Err(Error::NotDirectory.into());
        }
        if let Some(client) = self.clients.get_mut(&guest.gpr[3]) {
            client.folder = path.trim_end_matches('/').to_owned();
        }
        Ok(OK)
    }

    fn content_stat(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        let path = self.absolute(guest.gpr[3], path_argument(guest, 5)?);
        let output = buffer_argument(guest, 6)?;
        let target = self.roots.content(&path, false)?;
        write_stat(
            guest,
            output,
            &Resolved {
                writable: false,
                ..target
            },
        )
    }

    fn open_content(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        let path = path_argument(guest, 5)?;
        let result = self.open_content_file(guest, path.clone());
        if std::env::var_os("NWIIU_FS_TRACE").is_some() {
            eprintln!("FSOPEN result={result:?} path={path}");
        }
        result
    }

    fn open_content_file(&mut self, guest: &mut Guest, path: String) -> Result<i32, Failure> {
        let mode = mode_argument(guest, 6)?;
        let output = buffer_argument(guest, 7)?;
        let path = self.absolute(guest.gpr[3], path);
        if mode.write && host::path_below(&path, SHARED_SAVE_MOUNT).is_none() {
            return Err(Error::Permission.into());
        }
        let target = self.roots.content(&path, mode.creates())?;
        self.open(guest, target, mode, output)
    }

    fn open_save(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        let path = path_argument(guest, 6)?;
        let mode = mode_argument(guest, 7)?;
        let output = buffer_argument(guest, 8)?;
        let target = self.save_target(guest, &path, mode.creates())?;
        self.open(guest, target, mode, output)
    }

    fn open(
        &mut self,
        guest: &mut Guest,
        target: Resolved,
        mode: Mode,
        output: u32,
    ) -> Result<i32, Failure> {
        if target.path.is_dir() {
            return Err(Error::NotFile.into());
        }
        if mode.creates() {
            let parent = target.path.parent().ok_or(Error::InvalidPath)?;
            if !parent.is_dir() {
                return Err(Error::NotDirectory.into());
            }
            if !self.roots.in_saves(&host::canonical(parent)?) {
                return Err(Error::InvalidPath.into());
            }
        }
        // A bad address has to show before the host file is made or emptied.
        guest.write_word(output, 0)?;
        let mut file = mode.open(&target)?;
        let position = if mode.append && !mode.read {
            file.seek(SeekFrom::End(0))?
        } else {
            0
        };
        let handle = self.new_handle()?;
        guest.write_word(output, handle)?;
        let client = guest.gpr[3];
        self.files.insert(
            handle,
            OpenFile {
                client,
                target,
                file,
                position,
                mode,
            },
        );
        Ok(OK)
    }

    fn new_handle(&mut self) -> Result<u32, Error> {
        self.last_handle = self
            .last_handle
            .checked_add(1)
            .ok_or(Error::OutOfResources)?;
        Ok(self.last_handle)
    }

    fn file(&mut self, client: u32, handle: u32) -> Result<&mut OpenFile, Error> {
        self.files
            .get_mut(&handle)
            .filter(|file| file.client == client)
            .ok_or(Error::InvalidFile)
    }

    fn close_file(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        self.file(guest.gpr[3], guest.gpr[5])?;
        self.files.remove(&guest.gpr[5]);
        Ok(OK)
    }

    fn file_stat(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        let file = self.file(guest.gpr[3], guest.gpr[5])?;
        let output = buffer_argument(guest, 6)?;
        write_stat(guest, output, &file.target)
    }

    fn set_position(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        self.file(guest.gpr[3], guest.gpr[5])?.position = guest.gpr[6].into();
        Ok(OK)
    }

    fn read_next(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        self.read(guest, guest.gpr[8], None)
    }

    fn read_at(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        self.read(guest, guest.gpr[9], Some(guest.gpr[8].into()))
    }

    fn read(
        &mut self,
        guest: &mut Guest,
        handle: u32,
        position: Option<u64>,
    ) -> Result<i32, Failure> {
        let open = self.file(guest.gpr[3], handle)?;
        if !open.mode.read {
            return Err(Error::Permission.into());
        }
        let Some((buffer, total)) = transfer_arguments(guest)? else {
            return Ok(0);
        };
        if let Some(position) = position {
            open.position = position;
        }
        open.file
            .seek(SeekFrom::Start(open.position))
            .map_err(|_| Error::OutOfRange)?;
        let mut bytes = vec![0; CHUNK.min(total as usize)];
        let mut done = 0;
        while done < total {
            let wanted = bytes.len().min((total - done) as usize);
            let count = read_full(&mut open.file, &mut bytes[..wanted])?;
            guest
                .memory
                .write(buffer.wrapping_add(done), &bytes[..count])?;
            done += count as u32;
            if count < wanted {
                break;
            }
        }
        open.position += u64::from(done);
        if done == 0 {
            return Err(Error::EndOfFile.into());
        }
        Ok((done / guest.gpr[6]) as i32)
    }

    fn write(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        let open = self.file(guest.gpr[3], guest.gpr[8])?;
        if !open.mode.write || !open.target.writable {
            return Err(Error::Permission.into());
        }
        let Some((buffer, total)) = transfer_arguments(guest)? else {
            return Ok(0);
        };
        if buffer.checked_add(total - 1).is_none() {
            return Err(Error::InvalidBuffer.into());
        }
        let bytes = guest_bytes(guest, buffer, total)?;
        let start = if open.mode.append {
            SeekFrom::End(0)
        } else {
            SeekFrom::Start(open.position)
        };
        let start = open.file.seek(start).map_err(|_| Error::OutOfRange)?;
        open.file
            .write_all(&bytes)
            .map_err(|error| match error.kind() {
                io::ErrorKind::StorageFull => Error::Full,
                _ => Error::Access,
            })?;
        open.position = start + u64::from(total);
        Ok((total / guest.gpr[6]) as i32)
    }

    fn open_content_folder(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        let path = self.absolute(guest.gpr[3], path_argument(guest, 5)?);
        let output = buffer_argument(guest, 6)?;
        let target = self.roots.content(&path, false)?;
        self.open_folder(guest, &target, output)
    }

    fn open_save_folder(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        let path = path_argument(guest, 6)?;
        let output = buffer_argument(guest, 7)?;
        let target = self.save_target(guest, &path, false)?;
        self.open_folder(guest, &target, output)
    }

    fn open_folder(
        &mut self,
        guest: &mut Guest,
        target: &Resolved,
        output: u32,
    ) -> Result<i32, Failure> {
        let entries = self.roots.list(target)?.into_iter();
        let handle = self.new_handle()?;
        guest.write_word(output, handle)?;
        self.folders.insert(
            handle,
            OpenFolder {
                client: guest.gpr[3],
                entries,
            },
        );
        Ok(OK)
    }

    fn folder(&mut self, client: u32, handle: u32) -> Result<&mut OpenFolder, Error> {
        self.folders
            .get_mut(&handle)
            .filter(|folder| folder.client == client)
            .ok_or(Error::InvalidDirectory)
    }

    fn read_folder(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        let folder = self.folder(guest.gpr[3], guest.gpr[5])?;
        let output = buffer_argument(guest, 6)?;
        let entry = folder.entries.next().ok_or(Error::EndOfDirectory)?;
        let mut bytes = [0; DIRECTORY_ENTRY_SIZE];
        bytes[..STAT_SIZE].copy_from_slice(&stat_bytes(&entry));
        let length = entry.name.len().min(NAME_LIMIT);
        bytes[STAT_SIZE..STAT_SIZE + length].copy_from_slice(&entry.name.as_bytes()[..length]);
        guest.memory.write(output, &bytes)?;
        Ok(OK)
    }

    fn close_folder(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        self.folder(guest.gpr[3], guest.gpr[5])?;
        self.folders.remove(&guest.gpr[5]);
        Ok(OK)
    }

    fn init_saves(&mut self, _: &mut Guest) -> Result<i32, Failure> {
        if !self.roots.has_saves() {
            return Ok(NOT_FOUND);
        }
        self.saves_ready = true;
        // Titles use the shared slot without asking for it to be made. If it
        // cannot be, the calls that need it say so.
        self.make_save_slot(SHARED_SAVE_SLOT);
        Ok(OK)
    }

    fn shutdown_saves(&mut self, _: &mut Guest) -> Result<i32, Failure> {
        self.saves_ready = false;
        Ok(OK)
    }

    fn init_save_slot(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        if !self.saves_ready {
            return Ok(NOT_FOUND);
        }
        Ok(self.make_save_slot(guest.gpr[3] as u8))
    }

    fn make_save_slot(&self, slot: u8) -> i32 {
        if !self.roots.has_saves() {
            return NOT_FOUND;
        }
        self.roots
            .make_save_slot(slot)
            .map_or(STORAGE_FULL, |()| OK)
    }

    fn save_target(
        &self,
        guest: &Guest,
        path: &str,
        allow_missing: bool,
    ) -> Result<Resolved, Error> {
        if !self.roots.has_saves() {
            return Err(Error::NotFound);
        }
        if !self.saves_ready {
            return Err(Error::NotInit);
        }
        self.roots.save(guest.gpr[5] as u8, path, allow_missing)
    }

    /// Writes go straight to the host file, so nothing is waiting.
    fn flush_saves(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        self.save_target(guest, "", false)?;
        Ok(OK)
    }

    fn save_stat(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        let path = path_argument(guest, 6)?;
        let output = buffer_argument(guest, 7)?;
        let target = self.save_target(guest, &path, false)?;
        write_stat(guest, output, &target)
    }

    fn make_save_dir(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        let path = path_argument(guest, 6)?;
        let target = self.save_target(guest, &path, true)?.path;
        std::fs::create_dir(target)?;
        Ok(OK)
    }

    fn change_save_mode(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        let path = path_argument(guest, 6)?;
        self.save_target(guest, &path, false)?;
        Ok(OK)
    }

    fn remove_save(&mut self, guest: &mut Guest) -> Result<i32, Failure> {
        let path = path_argument(guest, 6)?;
        let target = self.save_target(guest, &path, false)?.path;
        if target.is_dir() {
            std::fs::remove_dir(target)?;
        } else {
            std::fs::remove_file(target)?;
        }
        Ok(OK)
    }
}

impl Library for Files {
    fn len(&self) -> usize {
        CALLS.len()
    }

    fn name(&self, index: usize) -> Name {
        Name {
            module: CALLS[index].module,
            symbol: CALLS[index].symbol,
        }
    }

    fn call(&mut self, index: usize, guest: &mut Guest) -> Result<(), Fault> {
        let status = self.run(CALLS[index].action, guest)?;
        guest.answer(status as u32)
    }
}

fn path_argument(guest: &Guest, register: usize) -> Result<String, Failure> {
    let path = guest.string(guest.gpr[register], PATH_LIMIT)?;
    path.ok_or(Error::InvalidPath.into())
}

fn mode_argument(guest: &Guest, register: usize) -> Result<Mode, Failure> {
    let mode = guest
        .string(guest.gpr[register], MODE_LIMIT)?
        .ok_or(Error::InvalidPath)?;
    Mode::parse(&mode).ok_or(Error::InvalidParam.into())
}

fn buffer_argument(guest: &Guest, register: usize) -> Result<u32, Failure> {
    match guest.gpr[register] {
        0 => Err(Error::InvalidBuffer.into()),
        address => Ok(address),
    }
}

/// The buffer and byte count of a read or write, or nothing if it is empty.
fn transfer_arguments(guest: &Guest) -> Result<Option<(u32, u32)>, Failure> {
    let total = u64::from(guest.gpr[6]) * u64::from(guest.gpr[7]);
    if total == 0 {
        return Ok(None);
    }
    let buffer = buffer_argument(guest, 5)?;
    let total = u32::try_from(total).map_err(|_| Error::InvalidBuffer)?;
    Ok(Some((buffer, total)))
}

/// Copied piece by piece, so a wrong size meets the end of the game's memory
/// before it takes much of the host's.
fn guest_bytes(guest: &Guest, address: u32, total: u32) -> Result<Vec<u8>, Failure> {
    let total = total as usize;
    let mut bytes = Vec::new();
    while bytes.len() < total {
        let start = bytes.len();
        bytes.resize(total.min(start + CHUNK), 0);
        guest
            .memory
            .read(address.wrapping_add(start as u32), &mut bytes[start..])?;
    }
    Ok(bytes)
}

fn read_full(file: &mut File, bytes: &mut [u8]) -> io::Result<usize> {
    let mut done = 0;
    while done < bytes.len() {
        match file.read(&mut bytes[done..]) {
            Ok(0) => break,
            Ok(count) => done += count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(done)
}

fn stat_bytes(entry: &Entry) -> [u8; STAT_SIZE] {
    let mut bytes = [0; STAT_SIZE];
    let fields = [
        (0x00, entry.flags),
        (0x04, entry.mode),
        (0x10, entry.size),
        (0x14, entry.size),
    ];
    for (offset, value) in fields {
        bytes[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
    }
    bytes
}

fn write_stat(guest: &mut Guest, output: u32, target: &Resolved) -> Result<i32, Failure> {
    guest
        .memory
        .write(output, &stat_bytes(&host::stat(target)?))?;
    Ok(OK)
}

fn shared_path(guest: &mut Guest, root: &str, folder: &str) -> Result<i32, Failure> {
    let name = path_argument(guest, 5)?;
    let path = format!(
        "{root}{:08x}/{:08x}/{folder}{name}\0",
        guest.gpr[3], guest.gpr[4]
    );
    let (buffer, size) = (guest.gpr[6], guest.gpr[7]);
    if buffer == 0 || path.len() > size as usize {
        return Ok(FATAL);
    }
    guest.memory.write(buffer, path.as_bytes())?;
    Ok(OK)
}
