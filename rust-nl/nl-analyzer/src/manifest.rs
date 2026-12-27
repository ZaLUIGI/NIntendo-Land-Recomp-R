//! The analysis as JSON. Every list is sorted by what it says, so the same
//! program gives the same bytes.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::Path;

use crate::analysis::{Analysis, DynamicTransfer, Function, Unresolved};
use crate::error::{Error, Result};
use crate::rpx::{ImportModule, Relocation, RpxImage, Section, Symbol};

fn text(out: &mut impl Write, value: &[u8]) -> io::Result<()> {
    out.write_all(b"\"")?;
    for part in value.split_inclusive(|&byte| byte < 0x20 || byte == b'"' || byte == b'\\') {
        let Some((&byte, plain)) = part.split_last() else {
            continue;
        };
        let escape: &[u8] = match byte {
            b'"' => b"\\\"",
            b'\\' => b"\\\\",
            0x08 => b"\\b",
            0x0C => b"\\f",
            b'\n' => b"\\n",
            b'\r' => b"\\r",
            b'\t' => b"\\t",
            0..0x20 => {
                out.write_all(plain)?;
                write!(out, "\\u00{byte:02x}")?;
                continue;
            }
            // The last part may end in an ordinary byte.
            _ => {
                out.write_all(part)?;
                continue;
            }
        };
        out.write_all(plain)?;
        out.write_all(escape)?;
    }
    out.write_all(b"\"")
}

fn address(out: &mut impl Write, value: u32) -> io::Result<()> {
    const DIGITS: &[u8; 16] = b"0123456789ABCDEF";
    let mut quoted = *b"\"0x00000000\"";
    for (place, slot) in quoted[3..11].iter_mut().enumerate() {
        *slot = DIGITS[(value >> (28 - 4 * place) & 0xF) as usize];
    }
    out.write_all(&quoted)
}

fn list<W: Write, T>(
    out: &mut W,
    items: impl IntoIterator<Item = T>,
    mut item: impl FnMut(&mut W, T) -> io::Result<()>,
) -> io::Result<()> {
    out.write_all(b"[")?;
    for (index, value) in items.into_iter().enumerate() {
        if index != 0 {
            out.write_all(b",")?;
        }
        item(out, value)?;
    }
    out.write_all(b"]")
}

/// What symbols are sorted by, the address first.
type SymbolKey<'a> = (u32, &'a [u8], u32, u32, u8, u8, u16);

fn symbol_key(symbol: &Symbol) -> SymbolKey<'_> {
    (
        symbol.value,
        &symbol.name,
        symbol.index,
        symbol.size,
        symbol.info,
        symbol.other,
        symbol.section_index,
    )
}

fn sorted_symbols<'a>(image: &'a RpxImage, indices: &[u32]) -> Result<Vec<&'a Symbol>> {
    let symbols: Result<Vec<_>> = indices.iter().map(|&index| image.symbol(index)).collect();
    let mut symbols = symbols?;
    symbols.sort_unstable_by_key(|symbol| symbol_key(symbol));
    Ok(symbols)
}

fn symbol_keys<'a>(symbols: &[&'a Symbol]) -> impl Iterator<Item = SymbolKey<'a>> {
    symbols.iter().map(|&symbol| symbol_key(symbol))
}

struct Import<'a> {
    module: &'a ImportModule,
    functions: Vec<&'a Symbol>,
    data: Vec<&'a Symbol>,
}

fn sorted_imports(image: &RpxImage) -> Result<Vec<Import<'_>>> {
    let mut imports = image
        .imports
        .iter()
        .map(|module| {
            Ok(Import {
                module,
                functions: sorted_symbols(image, &module.function_symbols)?,
                data: sorted_symbols(image, &module.data_symbols)?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    imports.sort_by(|a, b| {
        (a.module.name.cmp(&b.module.name))
            .then_with(|| symbol_keys(&a.functions).cmp(symbol_keys(&b.functions)))
            .then_with(|| symbol_keys(&a.data).cmp(symbol_keys(&b.data)))
    });
    Ok(imports)
}

fn sorted_relocations(image: &RpxImage) -> Result<Vec<(&Relocation, &Symbol)>> {
    let mut relocations = image
        .relocations
        .iter()
        .map(|relocation| Ok((relocation, image.symbol(relocation.symbol_index)?)))
        .collect::<Result<Vec<_>>>()?;
    relocations.sort_unstable_by(|&(a, a_symbol), &(b, b_symbol)| {
        (a.source_address.cmp(&b.source_address))
            .then_with(|| a_symbol.name.cmp(&b_symbol.name))
            .then_with(|| a.kind.cmp(&b.kind))
            .then_with(|| a.source_section_index.cmp(&b.source_section_index))
            .then_with(|| symbol_key(a_symbol).cmp(&symbol_key(b_symbol)))
            .then_with(|| a.addend.cmp(&b.addend))
            .then_with(|| a.target_address.cmp(&b.target_address))
    });
    Ok(relocations)
}

/// The fields that imports and exports share.
fn symbol(out: &mut impl Write, value: &Symbol, kind: Option<&str>) -> io::Result<()> {
    write!(out, "{{\"index\":{},\"name\":", value.index)?;
    text(out, &value.name)?;
    if let Some(kind) = kind {
        write!(out, ",\"kind\":\"{kind}\"")?;
    }
    out.write_all(b",\"address\":")?;
    address(out, value.value)?;
    write!(
        out,
        ",\"size\":{},\"info\":{},\"other\":{},\"section_index\":{}}}",
        value.size, value.info, value.other, value.section_index
    )
}

fn export_kind(value: &Symbol) -> &'static str {
    match value.elf_type() {
        0 => "notype",
        1 => "object",
        2 => "function",
        3 => "section",
        4 => "file",
        5 => "common",
        6 => "tls",
        10..=12 => "os_specific",
        13..=15 => "processor_specific",
        _ => "unknown",
    }
}

fn target(out: &mut impl Write, image: &RpxImage) -> io::Result<()> {
    out.write_all(b"{\"target\":{\"product_code\":")?;
    text(out, &image.target.product_code)?;
    out.write_all(b",\"title_id\":")?;
    text(out, &image.target.title_id)?;
    write!(
        out,
        ",\"title_version\":{},\"executable_format\":\"RPX\",\"architecture\":\"PowerPC\"\
         ,\"elf_class\":\"ELF32\",\"endianness\":\"big\",\"abi\":\"Cafe OS\",\"sha256\":",
        image.target.title_version
    )?;
    text(out, image.sha256.as_bytes())?;
    out.write_all(b",\"entry_point\":")?;
    address(out, image.entry_point)?;
    write!(out, ",\"input_size\":{}}}", image.input_size)
}

fn sections(out: &mut impl Write, image: &RpxImage) -> io::Result<()> {
    let mut sorted: Vec<&Section> = image.sections.iter().collect();
    sorted.sort_unstable_by_key(|s| {
        (
            (s.address, s.name.as_slice(), s.index, s.kind, s.flags),
            (s.stored_size, s.decompressed_size),
            (s.link, s.info, s.alignment, s.entry_size),
        )
    });
    list(out, sorted, |out, section| {
        write!(out, "{{\"index\":{},\"name\":", section.index)?;
        text(out, &section.name)?;
        write!(
            out,
            ",\"type\":{},\"flags\":{},\"address\":",
            section.kind, section.flags
        )?;
        address(out, section.address)?;
        write!(
            out,
            ",\"stored_size\":{},\"decompressed_size\":{},\"link\":{},\"info\":{}\
             ,\"alignment\":{},\"entry_size\":{}}}",
            section.stored_size,
            section.decompressed_size,
            section.link,
            section.info,
            section.alignment,
            section.entry_size
        )
    })
}

fn imports(out: &mut impl Write, imports: &[Import]) -> io::Result<()> {
    list(out, imports, |out, import| {
        out.write_all(b"{\"name\":")?;
        text(out, &import.module.name)?;
        out.write_all(b",\"functions\":")?;
        list(out, &import.functions, |out, value| {
            symbol(out, value, None)
        })?;
        out.write_all(b",\"data\":")?;
        list(out, &import.data, |out, value| symbol(out, value, None))?;
        out.write_all(b"}")
    })
}

fn relocations(out: &mut impl Write, sorted: &[(&Relocation, &Symbol)]) -> io::Result<()> {
    list(out, sorted, |out, &(relocation, target_symbol)| {
        write!(
            out,
            "{{\"source_section_index\":{},\"source_address\":",
            relocation.source_section_index
        )?;
        address(out, relocation.source_address)?;
        write!(out, ",\"type\":{},\"symbol\":", relocation.kind.code())?;
        symbol(out, target_symbol, None)?;
        write!(out, ",\"addend\":{},\"target_address\":", relocation.addend)?;
        match relocation.target_address {
            Some(value) => address(out, value)?,
            None => out.write_all(b"null")?,
        }
        out.write_all(b"}")
    })
}

fn function(out: &mut impl Write, value: &Function) -> io::Result<()> {
    out.write_all(b"{\"start\":")?;
    address(out, value.start)?;
    out.write_all(b",\"end\":")?;
    address(out, value.end)?;
    write!(
        out,
        ",\"instruction_count\":{},\"callers\":",
        value.instruction_count
    )?;
    list(out, &value.callers, |out, &from| address(out, from))?;
    out.write_all(b",\"callees\":")?;
    list(out, &value.callees, |out, &to| address(out, to))?;
    out.write_all(b",\"jump_table_targets\":")?;
    list(out, &value.jump_table_targets, |out, &to| address(out, to))?;
    out.write_all(b",\"discovery_reasons\":")?;
    list(out, &value.discovery_reasons, |out, reason| {
        text(out, reason.name().as_bytes())
    })?;
    out.write_all(b",\"dynamic_transfers\":")?;
    let mut transfers: Vec<DynamicTransfer> = value.dynamic_transfers.clone();
    transfers.sort_unstable();
    list(out, transfers, |out, transfer| {
        out.write_all(b"{\"address\":")?;
        address(out, transfer.address)?;
        write!(out, ",\"kind\":\"{}\"}}", transfer.kind.name())
    })?;
    out.write_all(b"}")
}

fn functions(out: &mut impl Write, analysis: &Analysis) -> io::Result<()> {
    let mut sorted: Vec<&Function> = analysis.functions.values().collect();
    sorted.sort_by(|a, b| {
        let key = |f: &Function| (f.start, f.end, f.instruction_count);
        (key(a).cmp(&key(b)))
            .then_with(|| a.callers.cmp(&b.callers))
            .then_with(|| a.callees.cmp(&b.callees))
            .then_with(|| a.jump_table_targets.cmp(&b.jump_table_targets))
            .then_with(|| a.discovery_reasons.cmp(&b.discovery_reasons))
            .then_with(|| {
                let transfers = |f: &Function| {
                    let mut transfers = f.dynamic_transfers.clone();
                    transfers.sort_unstable();
                    transfers
                };
                transfers(a).cmp(&transfers(b))
            })
    });
    list(out, sorted, function)
}

fn unresolved(out: &mut impl Write, analysis: &Analysis) -> io::Result<()> {
    let mut sorted: Vec<&Unresolved> = analysis.unresolved.iter().collect();
    sorted.sort_unstable();
    list(out, sorted, |out, record| {
        out.write_all(b"{\"address\":")?;
        address(out, record.address)?;
        write!(
            out,
            ",\"category\":\"{}\",\"reason\":",
            record.category.name()
        )?;
        text(out, record.reason.as_bytes())?;
        out.write_all(b"}")
    })
}

pub fn write_manifest(out: &mut impl Write, image: &RpxImage, analysis: &Analysis) -> Result<()> {
    let sorted_imports = sorted_imports(image)?;
    let exports = sorted_symbols(image, &image.exports)?;
    let sorted_relocations = sorted_relocations(image)?;
    let write = |out: &mut dyn Write| -> io::Result<()> {
        let mut out = out;
        target(&mut out, image)?;
        out.write_all(b",\"sections\":")?;
        sections(&mut out, image)?;
        out.write_all(b",\"imports\":")?;
        imports(&mut out, &sorted_imports)?;
        out.write_all(b",\"exports\":")?;
        list(&mut out, &exports, |out, value| {
            symbol(out, value, Some(export_kind(value)))
        })?;
        out.write_all(b",\"relocations\":")?;
        relocations(&mut out, &sorted_relocations)?;
        out.write_all(b",\"functions\":")?;
        functions(&mut out, analysis)?;
        out.write_all(b",\"unresolved\":")?;
        unresolved(&mut out, analysis)?;
        writeln!(
            out,
            ",\"summary\":{{\"section_count\":{},\"import_count\":{},\"export_count\":{}\
             ,\"relocation_count\":{},\"function_count\":{},\"unresolved_count\":{}}}}}",
            image.sections.len(),
            image.imports.len(),
            image.exports.len(),
            image.relocations.len(),
            analysis.functions.len(),
            analysis.unresolved.len()
        )
    };
    write(out).map_err(|_| Error::CannotWriteManifest)
}

/// Writes beside `output` and renames, so a failure leaves what was there.
pub fn write_manifest_file(
    output: impl AsRef<Path>,
    image: &RpxImage,
    analysis: &Analysis,
) -> Result<()> {
    let output = output.as_ref();
    let mut temporary = output.as_os_str().to_owned();
    temporary.push(".tmp");
    let write = || {
        let file = File::create(&temporary).map_err(|_| Error::CannotOpenManifest)?;
        let mut stream = BufWriter::new(file);
        write_manifest(&mut stream, image, analysis)?;
        stream.flush().map_err(|_| Error::CannotWriteManifest)?;
        drop(stream);
        fs::rename(&temporary, output)
            .map_err(|error| Error::CannotRenameManifest(error.to_string()))
    };
    write().inspect_err(|_| {
        // The first error is the one to report.
        let _ = fs::remove_file(&temporary);
    })
}
