//! The RPX file: an ELF32 big-endian image with compressed sections.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use zlib_rs::{Inflate, InflateFlush, Status, crc32::crc32};

use crate::config::Target;
use crate::error::{Error, Result};
use crate::hash::sha256;

pub const SHF_WRITE: u32 = 0x1;
pub const SHF_ALLOC: u32 = 0x2;
pub const SHF_EXEC: u32 = 0x4;
pub const SHF_RPL_ZLIB: u32 = 0x0800_0000;

pub const SHT_PROGBITS: u32 = 1;
pub const SHT_SYMTAB: u32 = 2;
pub const SHT_STRTAB: u32 = 3;
pub const SHT_RELA: u32 = 4;
pub const SHT_NOBITS: u32 = 8;
pub const SHT_RPL_EXPORTS: u32 = 0x8000_0001;
pub const SHT_RPL_IMPORTS: u32 = 0x8000_0002;
pub const SHT_RPL_CRCS: u32 = 0x8000_0003;
pub const SHT_RPL_FILE_INFO: u32 = 0x8000_0004;

const ELF_HEADER_SIZE: u16 = 52;
const ELF_TYPE_RPL: u16 = 0xFE01;
const ELF_MACHINE_POWERPC: u16 = 0x14;
const SECTION_HEADER_SIZE: u16 = 40;
const SYMBOL_SIZE: usize = 16;
const RELOCATION_SIZE: usize = 12;
const FILE_INFO_SIZE: usize = 64;
const FILE_INFO_MAGIC: u32 = 0xCAFE_0402;
/// No deflate stream unpacks to more than this many times its size.
const MAX_INFLATE_RATIO: u64 = 1032;
const ZLIB_WINDOW_BITS: u8 = 15;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Section {
    pub index: u32,
    pub name: Vec<u8>,
    pub kind: u32,
    pub flags: u32,
    pub address: u32,
    pub stored_size: u32,
    pub decompressed_size: u32,
    pub link: u32,
    pub info: u32,
    pub alignment: u32,
    pub entry_size: u32,
    /// Empty for a section that the file only reserves room for.
    pub data: Vec<u8>,
}

impl Section {
    pub fn is_executable(&self) -> bool {
        self.flags & SHF_EXEC != 0
    }

    pub fn is_code(&self) -> bool {
        self.kind == SHT_PROGBITS && self.is_executable()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Symbol {
    pub index: u32,
    pub name: Vec<u8>,
    pub value: u32,
    pub size: u32,
    pub info: u8,
    pub other: u8,
    pub section_index: u16,
}

impl Symbol {
    /// The ELF symbol type, the low half of `info`.
    pub fn elf_type(&self) -> u8 {
        self.info & 0x0F
    }
}

/// The relocations the loader understands, ordered by their ELF number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RelocationKind {
    Addr32,
    Addr16Lo,
    Addr16Hi,
    Addr16Ha,
    Rel24,
}

impl RelocationKind {
    pub fn from_code(code: u32) -> Option<Self> {
        match code {
            1 => Some(Self::Addr32),
            4 => Some(Self::Addr16Lo),
            5 => Some(Self::Addr16Hi),
            6 => Some(Self::Addr16Ha),
            10 => Some(Self::Rel24),
            _ => None,
        }
    }

    pub fn code(self) -> u32 {
        match self {
            Self::Addr32 => 1,
            Self::Addr16Lo => 4,
            Self::Addr16Hi => 5,
            Self::Addr16Ha => 6,
            Self::Rel24 => 10,
        }
    }

    /// How many bytes it changes.
    pub fn width(self) -> u32 {
        match self {
            Self::Addr32 | Self::Rel24 => 4,
            Self::Addr16Lo | Self::Addr16Hi | Self::Addr16Ha => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Relocation {
    pub source_section_index: u32,
    pub source_address: u32,
    pub kind: RelocationKind,
    /// Into `RpxImage::symbols`.
    pub symbol_index: u32,
    pub addend: i32,
    pub target_address: Option<u32>,
}

/// What the program takes from one library, as indices of symbols.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportModule {
    pub name: Vec<u8>,
    pub function_symbols: Vec<u32>,
    pub data_symbols: Vec<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileInfo {
    pub magic_version: u32,
    pub text_size: u32,
    pub text_alignment: u32,
    pub data_size: u32,
    pub data_alignment: u32,
    pub loader_info_size: u32,
    pub loader_info_alignment: u32,
    pub temp_size: u32,
    pub trampoline_adjustment: u32,
    pub sda_base: u32,
    pub sda2_base: u32,
    pub core_stack_size: u32,
    pub source_filename_offset: u32,
    pub flags: u32,
    pub system_heap_size: u32,
    pub tags_offset: u32,
}

#[derive(Debug, Clone, Default)]
pub struct RpxImage {
    pub target: Target,
    pub input_size: u64,
    pub sha256: String,
    pub entry_point: u32,
    pub sections: Vec<Section>,
    pub file_info: Option<FileInfo>,
    pub symbols: Vec<Symbol>,
    pub relocations: Vec<Relocation>,
    pub imports: Vec<ImportModule>,
    /// Indices of the exported symbols.
    pub exports: Vec<u32>,
}

impl RpxImage {
    pub fn section_containing(&self, address: u32) -> Option<&Section> {
        self.sections.iter().find(|section| {
            address >= section.address && address - section.address < section.decompressed_size
        })
    }

    pub fn symbol(&self, index: u32) -> Result<&Symbol> {
        self.symbols.get(index as usize).ok_or(Error::MissingSymbol)
    }
}

#[derive(Clone, Copy)]
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn slice(self, offset: usize, size: usize) -> Result<&'a [u8]> {
        offset
            .checked_add(size)
            .and_then(|end| self.0.get(offset..end))
            .ok_or(Error::Bounds)
    }

    fn array<const N: usize>(self, offset: usize) -> Result<[u8; N]> {
        self.slice(offset, N)?.try_into().map_err(|_| Error::Bounds)
    }

    fn u8(self, offset: usize) -> Result<u8> {
        self.array(offset).map(u8::from_be_bytes)
    }

    fn be16(self, offset: usize) -> Result<u16> {
        self.array(offset).map(u16::from_be_bytes)
    }

    fn be32(self, offset: usize) -> Result<u32> {
        self.array(offset).map(u32::from_be_bytes)
    }
}

/// The zero-terminated string at `offset` of a string table.
fn read_string(table: &[u8], offset: u32) -> Result<Vec<u8>> {
    let rest = table.get(offset as usize..).ok_or(Error::Bounds)?;
    if rest.is_empty() {
        return Err(Error::Bounds);
    }
    let end = rest.iter().position(|&byte| byte == 0);
    let text = end.and_then(|end| rest.get(..end));
    Ok(text.ok_or(Error::Validation)?.to_vec())
}

fn read_file(path: &Path) -> Result<Vec<u8>> {
    let mut input = File::open(path).map_err(|_| Error::CannotOpenInput(path.into()))?;
    let mut bytes = Vec::new();
    input
        .read_to_end(&mut bytes)
        .map_err(|_| Error::CannotReadInput(path.into()))?;
    Ok(bytes)
}

fn zeroed(size: usize) -> Result<Vec<u8>> {
    let mut buffer = Vec::new();
    buffer
        .try_reserve_exact(size)
        .map_err(|_| Error::OutOfMemory)?;
    buffer.resize(size, 0);
    Ok(buffer)
}

/// Unpacks a zlib stream that must give exactly `size` bytes. What follows the
/// stream is ignored.
fn inflate(packed: &[u8], size: u32) -> Result<Vec<u8>> {
    if u64::from(size) > (packed.len() as u64).saturating_mul(MAX_INFLATE_RATIO) {
        return Err(Error::Decompression);
    }
    // A stream needs room to reach its end, even an empty one.
    let mut output = zeroed((size as usize).max(1))?;
    let mut stream = Inflate::new(true, ZLIB_WINDOW_BITS);
    loop {
        let input = packed.get(stream.total_in() as usize..);
        let room = output.get_mut(stream.total_out() as usize..);
        let (Some(input), Some(room)) = (input, room) else {
            return Err(Error::Decompression);
        };
        match stream.decompress(input, room, InflateFlush::NoFlush) {
            Ok(Status::StreamEnd) => break,
            Ok(Status::Ok) => {}
            _ => return Err(Error::Decompression),
        }
    }
    if stream.total_out() != u64::from(size) {
        return Err(Error::Decompression);
    }
    output.truncate(size as usize);
    Ok(output)
}

struct Header {
    entry_point: u32,
    section_header_offset: u32,
    section_count: u16,
    string_table_index: u16,
}

fn read_header(reader: Reader) -> Result<Header> {
    if reader.u8(0)? != 0x7F
        || reader.u8(1)? != b'E'
        || reader.u8(2)? != b'L'
        || reader.u8(3)? != b'F'
        || reader.u8(4)? != 1
        || reader.u8(5)? != 2
        || reader.u8(7)? != 0xCA
        || reader.u8(8)? != 0xFE
        || reader.be16(16)? != ELF_TYPE_RPL
        || reader.be16(18)? != ELF_MACHINE_POWERPC
        || reader.be16(40)? != ELF_HEADER_SIZE
        || reader.be16(46)? != SECTION_HEADER_SIZE
    {
        return Err(Error::Validation);
    }
    Ok(Header {
        entry_point: reader.be32(24)?,
        section_header_offset: reader.be32(32)?,
        section_count: reader.be16(48)?,
        string_table_index: reader.be16(50)?,
    })
}

/// A section without its name, and where its name is.
fn read_section(reader: Reader, header: usize, index: u32) -> Result<(Section, u32)> {
    let fields = Reader(reader.slice(header, usize::from(SECTION_HEADER_SIZE))?);
    let name_offset = fields.be32(0)?;
    let kind = fields.be32(4)?;
    let stored_offset = fields.be32(16)?;
    let payload_size = fields.be32(20)?;
    let mut section = Section {
        index,
        name: Vec::new(),
        kind,
        flags: fields.be32(8)?,
        address: fields.be32(12)?,
        stored_size: if kind == SHT_NOBITS { 0 } else { payload_size },
        decompressed_size: payload_size,
        link: fields.be32(24)?,
        info: fields.be32(28)?,
        alignment: fields.be32(32)?,
        entry_size: fields.be32(36)?,
        data: Vec::new(),
    };
    if kind != SHT_NOBITS {
        let stored = reader.slice(stored_offset as usize, payload_size as usize)?;
        section.data = if section.flags & SHF_RPL_ZLIB != 0 {
            let (size, packed) = stored.split_first_chunk().ok_or(Error::Decompression)?;
            inflate(packed, u32::from_be_bytes(*size))?
        } else {
            stored.to_vec()
        };
        section.decompressed_size = section.data.len() as u32;
    }
    Ok((section, name_offset))
}

/// Whether a whole instruction of the program's code is at the entry point.
fn is_entry_point(sections: &[Section], entry_point: u32) -> bool {
    entry_point.is_multiple_of(4)
        && sections.iter().any(|section| {
            let size = (section.decompressed_size as usize).min(section.data.len());
            section.is_code()
                && entry_point >= section.address
                && size >= 4
                && (entry_point - section.address) as usize <= size - 4
        })
}

fn name_sections(sections: &mut [Section], name_offsets: &[u32], table: usize) -> Result<()> {
    let table = sections
        .get(table)
        .filter(|section| section.kind == SHT_STRTAB)
        .ok_or(Error::Validation)?;
    let names = table.data.clone();
    for (section, &offset) in sections.iter_mut().zip(name_offsets) {
        if offset == 0 && names.is_empty() {
            continue;
        }
        section.name = read_string(&names, offset)?;
    }
    Ok(())
}

fn read_file_info(sections: &[Section]) -> Result<FileInfo> {
    let mut found = None;
    for section in sections.iter().filter(|s| s.kind == SHT_RPL_FILE_INFO) {
        if found.is_some() || section.data.len() < FILE_INFO_SIZE {
            return Err(Error::Validation);
        }
        let info = Reader(&section.data);
        found = Some(FileInfo {
            magic_version: info.be32(0)?,
            text_size: info.be32(4)?,
            text_alignment: info.be32(8)?,
            data_size: info.be32(12)?,
            data_alignment: info.be32(16)?,
            loader_info_size: info.be32(20)?,
            loader_info_alignment: info.be32(24)?,
            temp_size: info.be32(28)?,
            trampoline_adjustment: info.be32(32)?,
            sda_base: info.be32(36)?,
            sda2_base: info.be32(40)?,
            core_stack_size: info.be32(44)?,
            source_filename_offset: info.be32(48)?,
            flags: info.be32(52)?,
            system_heap_size: info.be32(56)?,
            tags_offset: info.be32(60)?,
        });
    }
    found
        .filter(|info| info.magic_version == FILE_INFO_MAGIC)
        .ok_or(Error::Validation)
}

/// Checks each section against the file's table of checksums, if it has one.
fn check_crcs(sections: &[Section]) -> Result<()> {
    let Some(table) = sections.iter().find(|s| s.kind == SHT_RPL_CRCS) else {
        return Ok(());
    };
    let expected = Reader(&table.data);
    for (index, section) in sections.iter().enumerate() {
        let wanted = expected.be32(index * 4)?;
        if wanted != 0 && crc32(0, &section.data) != wanted {
            return Err(Error::Crc);
        }
    }
    Ok(())
}

/// Where a symbol table's symbols are in the image's list.
#[derive(Clone, Copy, Default)]
struct SymbolRange {
    first: usize,
    count: usize,
}

fn read_symbols(sections: &[Section]) -> Result<(Vec<Symbol>, Vec<SymbolRange>)> {
    let mut symbols: Vec<Symbol> = Vec::new();
    let mut ranges = vec![SymbolRange::default(); sections.len()];
    for (section, range) in sections.iter().zip(&mut ranges) {
        if section.kind != SHT_SYMTAB {
            continue;
        }
        let strings = sections
            .get(section.link as usize)
            .filter(|strings| strings.kind == SHT_STRTAB)
            .ok_or(Error::Validation)?;
        if section.entry_size as usize != SYMBOL_SIZE
            || !section.data.len().is_multiple_of(SYMBOL_SIZE)
        {
            return Err(Error::Validation);
        }
        *range = SymbolRange {
            first: symbols.len(),
            count: section.data.len() / SYMBOL_SIZE,
        };
        for entry in section.data.as_chunks::<SYMBOL_SIZE>().0 {
            let fields = Reader(entry);
            symbols.push(Symbol {
                index: symbols.len() as u32,
                name: read_string(&strings.data, fields.be32(0)?)?,
                value: fields.be32(4)?,
                size: fields.be32(8)?,
                info: fields.u8(12)?,
                other: fields.u8(13)?,
                section_index: fields.be16(14)?,
            });
        }
    }
    Ok((symbols, ranges))
}

/// Sorts symbol indices by address, then name.
fn sort_symbols(indices: &mut [u32], symbols: &[Symbol]) {
    let key = |index: u32| {
        let symbol = symbols.get(index as usize);
        (symbol.map(|s| (s.value, s.name.as_slice())), index)
    };
    indices.sort_unstable_by(|&a, &b| key(a).cmp(&key(b)));
}

/// Sorts the symbols of import and export sections into the image's lists.
fn read_links(image: &mut RpxImage) {
    let mut modules: HashMap<&[u8], usize> = HashMap::new();
    for symbol in &image.symbols {
        let Some(section) = image.sections.get(usize::from(symbol.section_index)) else {
            continue;
        };
        let (name, is_function) = if let Some(name) = section.name.strip_prefix(b".fimport_") {
            (name, true)
        } else if let Some(name) = section.name.strip_prefix(b".dimport_") {
            (name, false)
        } else {
            if section.kind == SHT_RPL_EXPORTS {
                image.exports.push(symbol.index);
            }
            continue;
        };
        let name = name.strip_suffix(b".rpl").unwrap_or(name);
        let place = *modules.entry(name).or_insert_with(|| {
            image.imports.push(ImportModule {
                name: name.to_vec(),
                ..ImportModule::default()
            });
            image.imports.len() - 1
        });
        let module = &mut image.imports[place];
        if is_function {
            module.function_symbols.push(symbol.index);
        } else {
            module.data_symbols.push(symbol.index);
        }
    }
    image.imports.sort_by(|a, b| a.name.cmp(&b.name));
    for module in &mut image.imports {
        sort_symbols(&mut module.function_symbols, &image.symbols);
        sort_symbols(&mut module.data_symbols, &image.symbols);
    }
    sort_symbols(&mut image.exports, &image.symbols);
}

fn read_relocations(image: &mut RpxImage, ranges: &[SymbolRange]) -> Result<()> {
    for section in image.sections.iter().filter(|s| s.kind == SHT_RELA) {
        let source = image.sections.get(section.info as usize);
        let table = image.sections.get(section.link as usize);
        let range = ranges.get(section.link as usize);
        let (Some(source), Some(table), Some(range)) = (source, table, range) else {
            return Err(Error::Validation);
        };
        if section.entry_size as usize != RELOCATION_SIZE
            || table.kind != SHT_SYMTAB
            || !section.data.len().is_multiple_of(RELOCATION_SIZE)
        {
            return Err(Error::Validation);
        }
        for entry in section.data.as_chunks::<RELOCATION_SIZE>().0 {
            let fields = Reader(entry);
            let info = fields.be32(4)?;
            let table_index = (info >> 8) as usize;
            let kind = RelocationKind::from_code(info & 0xFF)
                .ok_or(Error::UnsupportedRelocation(info & 0xFF))?;
            let source_address = fields.be32(0)?;
            let inside = source_address
                .checked_sub(source.address)
                .zip(source.decompressed_size.checked_sub(kind.width()))
                .is_some_and(|(offset, last)| offset <= last);
            if !inside || table_index >= range.count {
                return Err(Error::Validation);
            }
            let symbol_index = (range.first + table_index) as u32;
            let symbol = image
                .symbols
                .get(symbol_index as usize)
                .ok_or(Error::Validation)?;
            let addend = fields.be32(8)? as i32;
            let target = i64::from(symbol.value) + i64::from(addend);
            image.relocations.push(Relocation {
                source_section_index: section.info,
                source_address,
                kind,
                symbol_index,
                addend,
                target_address: Some(u32::try_from(target).map_err(|_| Error::Validation)?),
            });
        }
    }
    Ok(())
}

pub fn parse_rpx(bytes: &[u8], target: Target) -> Result<RpxImage> {
    let hash = sha256(bytes);
    let reader = Reader(bytes);
    let header = read_header(reader)?;
    if header.section_count == 0
        || header.string_table_index >= header.section_count
        || (target.verifies_hash() && hash.as_bytes() != target.sha256)
        || (target.pins_entry_point() && header.entry_point != target.entry_point)
    {
        return Err(Error::Validation);
    }

    let mut sections = Vec::with_capacity(usize::from(header.section_count));
    let mut name_offsets = Vec::with_capacity(usize::from(header.section_count));
    for index in 0..u32::from(header.section_count) {
        let offset = (header.section_header_offset as usize)
            .checked_add(index as usize * usize::from(SECTION_HEADER_SIZE))
            .ok_or(Error::Bounds)?;
        let (section, name_offset) = read_section(reader, offset, index)?;
        sections.push(section);
        name_offsets.push(name_offset);
    }
    if !is_entry_point(&sections, header.entry_point) {
        return Err(Error::Validation);
    }
    let string_table = usize::from(header.string_table_index);
    name_sections(&mut sections, &name_offsets, string_table)?;
    let file_info = read_file_info(&sections)?;
    check_crcs(&sections)?;
    let (symbols, ranges) = read_symbols(&sections)?;

    let mut image = RpxImage {
        target,
        input_size: bytes.len() as u64,
        sha256: hash,
        entry_point: header.entry_point,
        sections,
        file_info: Some(file_info),
        symbols,
        ..RpxImage::default()
    };
    read_links(&mut image);
    read_relocations(&mut image, &ranges)?;
    Ok(image)
}

pub fn load_rpx(path: impl AsRef<Path>, target: Target) -> Result<RpxImage> {
    parse_rpx(&read_file(path.as_ref())?, target)
}
