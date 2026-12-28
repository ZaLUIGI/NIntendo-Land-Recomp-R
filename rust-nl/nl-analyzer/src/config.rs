//! Game profiles, a small subset of TOML: comments, `[table]` headers and
//! `key = value` with a basic string, an integer or a boolean.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

/// One game build. Every gate is optional: an empty `sha256` accepts any
/// well-formed program and a zero `entry_point` adopts the image's own.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Target {
    pub product_code: Vec<u8>,
    pub title_id: Vec<u8>,
    pub title_version: u32,
    pub sha256: Vec<u8>,
    pub entry_point: u32,
    pub name: Vec<u8>,
}

impl Target {
    pub fn verifies_hash(&self) -> bool {
        !self.sha256.is_empty()
    }

    /// Address 0 is never an entry point, so it means unset.
    pub fn pins_entry_point(&self) -> bool {
        self.entry_point != 0
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Controllers {
    /// Every pad is a Pro Controller.
    #[default]
    Pro,
    /// The first pad is the GamePad, the others are Wii Remotes held sideways.
    GamepadAndRemotes,
}

/// How the windowed port presents the game, from the `[port]` table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortSettings {
    pub fullscreen: bool,
    /// Shows the GamePad screen in a second window from the start.
    pub gamepad_window: bool,
    pub controllers: Controllers,
}

impl Default for PortSettings {
    fn default() -> Self {
        Self {
            fullscreen: true,
            gamepad_window: false,
            controllers: Controllers::Pro,
        }
    }
}

/// When players hold their Wii Remotes on the side: while the word at
/// `address` is one of `values`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SidewaysRemote {
    pub address: u32,
    pub values: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameConfig {
    pub project_name: Vec<u8>,
    pub platform: Vec<u8>,
    pub target: Target,
    pub input: Vec<u8>,
    pub output_dir: Vec<u8>,
    pub title_root: Vec<u8>,
    pub save_root: Vec<u8>,
    /// A function list exported by Ghidra, recorded so a profile keeps it.
    pub symbols_csv: Vec<u8>,
    /// Guest address to the name of a native routine of the runtime.
    pub hle_hooks: BTreeMap<u32, Vec<u8>>,
    /// Start to end of code in which no thread's turn may end, for data that
    /// threads share without a lock.
    pub whole_code: BTreeMap<u32, u32>,
    pub sideways_remote: SidewaysRemote,
    /// Links the Rust core into the runtime, which answers the `nl_*` hooks.
    pub rust_core: bool,
    pub port: PortSettings,
    /// 0 keeps the generator's own default.
    pub blocks_per_shard: u32,
    pub target_prefix_override: Vec<u8>,
    pub source_path: PathBuf,
}

impl Default for GameConfig {
    fn default() -> Self {
        Self {
            project_name: Vec::new(),
            platform: b"WiiU".to_vec(),
            target: Target::default(),
            input: Vec::new(),
            output_dir: b"export".to_vec(),
            title_root: Vec::new(),
            save_root: Vec::new(),
            symbols_csv: Vec::new(),
            hle_hooks: BTreeMap::new(),
            whole_code: BTreeMap::new(),
            sideways_remote: SidewaysRemote::default(),
            rust_core: false,
            port: PortSettings::default(),
            blocks_per_shard: 0,
            target_prefix_override: Vec::new(),
            source_path: PathBuf::new(),
        }
    }
}

impl GameConfig {
    /// The override if set, else the project name, reduced to lowercase
    /// letters, digits and dashes so that build targets can carry it.
    pub fn target_prefix(&self) -> String {
        let source = if self.target_prefix_override.is_empty() {
            &self.project_name
        } else {
            &self.target_prefix_override
        };
        let mut prefix = String::with_capacity(source.len());
        for &byte in source {
            if byte.is_ascii_alphanumeric() {
                prefix.push(char::from(byte.to_ascii_lowercase()));
            } else if !prefix.is_empty() && !prefix.ends_with('-') {
                prefix.push('-');
            }
        }
        prefix.truncate(prefix.trim_end_matches('-').len());
        if prefix.is_empty() || prefix.starts_with(|c: char| c.is_ascii_digit()) {
            prefix.insert(0, 'g');
        }
        prefix
    }
}

#[derive(Clone, Copy)]
enum Table {
    Root,
    Target,
    HleHooks,
    WholeCode,
    SidewaysRemote,
    System,
    Port,
}

/// The number of the line being read, for the errors.
#[derive(Clone, Copy)]
struct Line(usize);

impl Line {
    fn error(self, message: impl Into<Vec<u8>>) -> Error {
        Error::Config {
            line: self.0,
            message: message.into(),
        }
    }

    fn unknown(self, what: &str, key: &[u8]) -> Error {
        let message = [b"unknown ", what.as_bytes(), b" '", key, b"'"].concat();
        self.error(message)
    }

    /// Drops a trailing `#` comment, but not a `#` inside a string.
    fn strip_comment(self, text: &[u8]) -> Result<&[u8]> {
        let mut quoted = false;
        let comment = text.split(|&byte| {
            quoted ^= byte == b'"';
            byte == b'#' && !quoted
        });
        let kept = comment.into_iter().next().unwrap_or_default();
        if kept.len() < text.len() {
            return Ok(kept);
        }
        if quoted {
            return Err(self.error("unterminated string"));
        }
        Ok(text)
    }

    fn string(self, token: &[u8]) -> Result<Vec<u8>> {
        let inner = token
            .strip_prefix(b"\"")
            .and_then(|rest| rest.strip_suffix(b"\""))
            .ok_or_else(|| self.error("expected a quoted string"))?;
        let mut value = Vec::with_capacity(inner.len());
        let mut bytes = inner.iter();
        while let Some(&byte) = bytes.next() {
            if byte != b'\\' {
                value.push(byte);
                continue;
            }
            value.push(match bytes.next() {
                Some(b'"') => b'"',
                Some(b'\\') => b'\\',
                Some(b'n') => b'\n',
                Some(b't') => b'\t',
                Some(_) => return Err(self.error("unsupported escape in string")),
                None => return Err(self.error("trailing escape in string")),
            });
        }
        Ok(value)
    }

    fn number(self, digits: &[u8], radix: u32, what: &str) -> Result<u32> {
        // The standard parser would take a leading sign.
        let value = str::from_utf8(digits)
            .ok()
            .filter(|_| digits.iter().all(|&b| char::from(b).is_digit(radix)))
            .and_then(|text| u64::from_str_radix(text, radix).ok());
        let Some(value) = value else {
            let article = if what == "integer" { "an" } else { "a" };
            return Err(self.error(format!("expected {article} {what}")));
        };
        u32::try_from(value).map_err(|_| self.error(format!("{what} does not fit in 32 bits")))
    }

    fn u32(self, token: &[u8]) -> Result<u32> {
        match hex_digits(token) {
            Some(digits) => self.number(digits, 16, "integer"),
            None => self.number(token, 10, "integer"),
        }
    }

    /// Addresses may be bare hex, without the `0x` that integers need.
    fn address(self, token: &[u8]) -> Result<u32> {
        if hex_digits(token).is_some() {
            self.u32(token)
        } else {
            self.number(token, 16, "guest address")
        }
    }

    fn bool(self, token: &[u8]) -> Result<bool> {
        match token {
            b"true" => Ok(true),
            b"false" => Ok(false),
            _ => Err(self.error("expected true or false")),
        }
    }

    fn key(self, token: &[u8]) -> Result<Vec<u8>> {
        match token.first() {
            Some(b'"') => self.string(token),
            None => Err(self.error("empty key")),
            Some(_) => {
                let allowed = |b: &u8| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-';
                if token.iter().all(allowed) {
                    Ok(token.to_vec())
                } else {
                    Err(self.error("unquoted key has an unsupported character"))
                }
            }
        }
    }

    fn table(self, header: &[u8]) -> Result<Table> {
        let inner = header
            .strip_prefix(b"[")
            .and_then(|rest| rest.strip_suffix(b"]"))
            .filter(|_| header.len() >= 3)
            .ok_or_else(|| self.error("malformed table header"))?;
        let name = self.key(trim(inner))?;
        match name.as_slice() {
            b"target" => Ok(Table::Target),
            b"hle_hooks" => Ok(Table::HleHooks),
            b"whole_code" => Ok(Table::WholeCode),
            b"sideways_remote" => Ok(Table::SidewaysRemote),
            b"system" => Ok(Table::System),
            b"port" => Ok(Table::Port),
            _ => Err(self.unknown("table", &name)),
        }
    }
}

fn hex_digits(token: &[u8]) -> Option<&[u8]> {
    token
        .strip_prefix(b"0x")
        .or_else(|| token.strip_prefix(b"0X"))
        .filter(|digits| !digits.is_empty())
}

fn trim(mut text: &[u8]) -> &[u8] {
    while let [b' ' | b'\t' | b'\r', rest @ ..] = text {
        text = rest;
    }
    while let [rest @ .., b' ' | b'\t' | b'\r'] = text {
        text = rest;
    }
    text
}

fn assign_root(config: &mut GameConfig, key: &[u8], value: &[u8], line: Line) -> Result<()> {
    let text = match key {
        b"project_name" => &mut config.project_name,
        b"platform" => &mut config.platform,
        b"input" | b"input_rpx" => &mut config.input,
        b"output_dir" => &mut config.output_dir,
        b"title_root" => &mut config.title_root,
        b"save_root" => &mut config.save_root,
        b"symbols_csv" => &mut config.symbols_csv,
        b"target_prefix" => &mut config.target_prefix_override,
        b"blocks_per_shard" => {
            config.blocks_per_shard = line.u32(value)?;
            return Ok(());
        }
        b"rust_core" => {
            config.rust_core = line.bool(value)?;
            return Ok(());
        }
        _ => return Err(line.unknown("key", key)),
    };
    *text = line.string(value)?;
    Ok(())
}

fn assign_target(target: &mut Target, key: &[u8], value: &[u8], line: Line) -> Result<()> {
    match key {
        b"product_code" => target.product_code = line.string(value)?,
        b"title_id" => target.title_id = line.string(value)?,
        b"title_version" => target.title_version = line.u32(value)?,
        b"sha256" => target.sha256 = line.string(value)?,
        b"entry_point" => target.entry_point = line.u32(value)?,
        b"name" => target.name = line.string(value)?,
        // Lets a profile keep its digest on record without enforcing it.
        b"verify_hash" => {
            if !line.bool(value)? {
                target.sha256.clear();
            }
        }
        _ => return Err(line.unknown("[target] key", key)),
    }
    Ok(())
}

fn assign_port(port: &mut PortSettings, key: &[u8], value: &[u8], line: Line) -> Result<()> {
    match key {
        b"fullscreen" => port.fullscreen = line.bool(value)?,
        b"gamepad_window" => port.gamepad_window = line.bool(value)?,
        b"controllers" => {
            port.controllers = match line.string(value)?.as_slice() {
                b"pro" => Controllers::Pro,
                b"gamepad-and-remotes" => Controllers::GamepadAndRemotes,
                _ => {
                    let message = "controllers must be \"pro\" or \"gamepad-and-remotes\"";
                    return Err(line.error(message));
                }
            }
        }
        _ => return Err(line.unknown("[port] key", key)),
    }
    Ok(())
}

fn assign_sideways(
    sideways: &mut SidewaysRemote,
    key: &[u8],
    value: &[u8],
    line: Line,
) -> Result<()> {
    match key {
        b"address" => sideways.address = line.address(value)?,
        b"values" => {
            let text = line.string(value)?;
            let values = text.split(|&byte| byte == b',');
            sideways.values = values
                .map(|value| line.u32(trim(value)))
                .collect::<Result<_>>()?;
        }
        _ => return Err(line.unknown("[sideways_remote] key", key)),
    }
    Ok(())
}

fn assign(
    config: &mut GameConfig,
    table: Table,
    key: &[u8],
    value: &[u8],
    line: Line,
) -> Result<()> {
    match table {
        Table::Root => assign_root(config, key, value, line)?,
        Table::Target => assign_target(&mut config.target, key, value, line)?,
        Table::Port => assign_port(&mut config.port, key, value, line)?,
        Table::SidewaysRemote => assign_sideways(&mut config.sideways_remote, key, value, line)?,
        Table::System => {
            if key != b"platform" {
                return Err(line.unknown("[system] key", key));
            }
            config.platform = line.string(value)?;
        }
        Table::WholeCode => {
            let start = line.address(key)?;
            let end = line.address(&line.string(value)?)?;
            if end <= start {
                return Err(line.error("the code must end after its start"));
            }
            match config.whole_code.entry(start) {
                Entry::Vacant(slot) => slot.insert(end),
                Entry::Occupied(_) => return Err(line.error("duplicate start address")),
            };
        }
        Table::HleHooks => {
            let address = line.address(key)?;
            let name = line.string(value)?;
            match config.hle_hooks.entry(address) {
                Entry::Vacant(slot) => slot.insert(name),
                Entry::Occupied(_) => return Err(line.error("duplicate hook address")),
            };
        }
    }
    Ok(())
}

pub fn parse_game_config(text: &[u8], origin: impl Into<PathBuf>) -> Result<GameConfig> {
    let mut config = GameConfig {
        source_path: origin.into(),
        ..GameConfig::default()
    };
    let mut table = Table::Root;
    for (index, raw) in text.split(|&byte| byte == b'\n').enumerate() {
        let line = Line(index + 1);
        let content = trim(line.strip_comment(raw)?);
        match content.first() {
            None => {}
            Some(b'[') => table = line.table(content)?,
            Some(_) => {
                let mut sides = content.splitn(2, |&byte| byte == b'=');
                let (Some(key), Some(value)) = (sides.next(), sides.next()) else {
                    return Err(line.error("expected key = value"));
                };
                let key = line.key(trim(key))?;
                let value = trim(value);
                if value.is_empty() {
                    return Err(line.error("missing value"));
                }
                assign(&mut config, table, &key, value, line)?;
            }
        }
    }
    if config.project_name.is_empty() {
        return Err(Error::MissingProjectName);
    }
    if config.target.name.is_empty() {
        config.target.name = config.project_name.clone();
    }
    Ok(config)
}

pub fn load_game_config(path: impl AsRef<Path>) -> Result<GameConfig> {
    let path = path.as_ref();
    let mut input = File::open(path).map_err(|_| Error::CannotOpenConfig(path.into()))?;
    let mut text = Vec::new();
    input
        .read_to_end(&mut text)
        .map_err(|_| Error::CannotReadConfig(path.into()))?;
    parse_game_config(&text, path)
}
