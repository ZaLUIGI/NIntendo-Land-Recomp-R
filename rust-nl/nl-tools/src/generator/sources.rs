//! The C++ and CMake files of a project.

use std::collections::BTreeMap;
use std::fmt::Write;

use nl_analyzer::GameConfig;

const RUNNER_HEAD: &str = include_str!("templates/runner_head.cpp");
const RUNNER_MAIN: &str = include_str!("templates/runner_main.cpp");
const MODULE_HEAD: &str = include_str!("templates/module_head.cpp");
const MODULE_TAIL: &str = include_str!("templates/module_tail.cpp");
const REGISTRY_LOOKUP: &str = include_str!("templates/registry_lookup.cpp");
const REGISTRY_HOOKS: &str = include_str!("templates/registry_hooks.cpp");
const TITLE_ID_DIGITS: usize = 16;

pub fn shard_name(index: usize) -> String {
    format!("block_{index:04}.rs")
}

/// A profile's text as a C++ literal. Nothing in it is trusted: what is not
/// printable ASCII becomes `?`.
fn literal(value: &[u8]) -> String {
    let mut text = String::from('"');
    for &byte in value {
        match byte {
            b'"' | b'\\' => text.extend(['\\', char::from(byte)]),
            0x20..0x7F => text.push(char::from(byte)),
            _ => text.push('?'),
        }
    }
    text.push('"');
    text
}

/// A title id is 16 hex digits; anything else gives 0.
fn title_id_value(text: &[u8]) -> u64 {
    std::str::from_utf8(text)
        .ok()
        .filter(|text| text.len() == TITLE_ID_DIGITS)
        .filter(|text| text.bytes().all(|b| b.is_ascii_hexdigit()))
        .and_then(|text| u64::from_str_radix(text, 16).ok())
        .unwrap_or(0)
}

/// `starts` are the block addresses in order.
pub fn registry(starts: &[u32], per_shard: usize, hooks: &BTreeMap<u32, Vec<u8>>) -> Vec<u8> {
    let shard_count = starts.len().div_ceil(per_shard);
    let mut text = String::from(
        "#include \"runtime/executor.h\"\n\
         #include \"runtime/native_hooks.h\"\n\n\
         #include <algorithm>\n\
         #include <array>\n\
         #include <cstdlib>\n\
         #include <string_view>\n\
         #include <vector>\n\
         #include <cstdint>\n\n",
    );
    for shard in 0..shard_count {
        let _ = writeln!(
            text,
            "extern \"C\" void dispatch_recompiled_blocks_{shard:04}\
             (nwii::runtime::CPUContext&, nwii::runtime::GuestMemory&);\n\
             extern \"C\" void register_recompiled_blocks_{shard:04}\
             (nwii::runtime::Executor& executor);"
        );
    }
    let _ = writeln!(
        text,
        "\nnamespace {{\n\
         struct RecompiledBlock {{\n    \
             uint32_t address;\n    \
             nwii::runtime::NativeThunk thunk;\n\
         }};\n\
         constexpr std::array<RecompiledBlock, {}> kRecompiledBlocks{{{{",
        starts.len()
    );
    for (index, start) in starts.iter().enumerate() {
        let shard = index / per_shard;
        let _ = writeln!(
            text,
            "    {{0x{start:08X}, &dispatch_recompiled_blocks_{shard:04}}},"
        );
    }
    let low = starts.first().copied().unwrap_or(0);
    let high = starts.last().map_or(0, |last| last.wrapping_add(4));
    let _ = writeln!(
        text,
        "}}}};\n\
         constexpr uint32_t kBlockRangeLo = 0x{low:08X};\n\
         constexpr uint32_t kBlockRangeHi = 0x{high:08X};\n\
         }}\n"
    );
    text += REGISTRY_LOOKUP;
    for shard in 0..shard_count {
        let _ = writeln!(text, "    register_recompiled_blocks_{shard:04}(executor);");
    }
    let _ = writeln!(
        text,
        "}}\n\n\
         namespace {{\n\
         struct ProfileHook {{\n    \
             uint32_t address;\n    \
             std::string_view name;\n\
         }};\n\
         constexpr std::array<ProfileHook, {}> kProfileHooks{{{{",
        hooks.len()
    );
    for (address, name) in hooks {
        let _ = writeln!(text, "    {{0x{address:08X}, {}}},", literal(name));
    }
    text += "}};\n}\n\n";
    text += REGISTRY_HOOKS;
    text.into_bytes()
}

/// The profile's gates and hooks, so that the built program never has to find
/// the profile again.
fn profile(config: &GameConfig) -> String {
    let target = &config.target;
    let mut text = String::new();
    let _ = write!(
        text,
        "namespace {{\n\
         nwiiu::analyzer::Target profile_target() {{\n    \
             nwiiu::analyzer::Target target;\n    \
             target.product_code = {};\n    \
             target.title_id = {};\n    \
             target.title_version = {}u;\n    \
             target.sha256 = {};\n    \
             target.entry_point = 0x{:X}u;\n    \
             target.name = {};\n    \
             return target;\n\
         }}\n\n\
         std::map<uint32_t, std::string> profile_hooks() {{\n    \
             return {{\n",
        literal(&target.product_code),
        literal(&target.title_id),
        target.title_version,
        literal(&target.sha256),
        target.entry_point,
        literal(&target.name),
    );
    for (address, name) in &config.hle_hooks {
        let _ = writeln!(text, "        {{0x{address:X}u, {}}},", literal(name));
    }
    text += "    };\n\
             }\n\n\
             void keep_code_whole(nwii::runtime::Machine& machine) {\n    \
                 static_cast<void>(machine);\n";
    for (start, end) in &config.whole_code {
        let _ = writeln!(text, "    machine.keep_whole(0x{start:X}u, 0x{end:X}u);");
    }
    text + "}\n} // namespace\n\n"
}

pub fn runner(config: &GameConfig) -> Vec<u8> {
    [RUNNER_HEAD, &profile(config), RUNNER_MAIN]
        .concat()
        .into_bytes()
}

pub fn module(config: &GameConfig) -> Vec<u8> {
    // The host matches the title id against the title it loaded.
    let identity = format!(
        "    0x{:016X}ULL,\n    {}u,\n",
        title_id_value(&config.target.title_id),
        config.target.title_version
    );
    [MODULE_HEAD, &identity, MODULE_TAIL].concat().into_bytes()
}

pub fn cmake(shard_count: usize, prefix: &str) -> String {
    let shards: String = (0..shard_count)
        .map(|index| format!("    ${{CMAKE_CURRENT_LIST_DIR}}/{}\n", shard_name(index)))
        .collect();
    let code = format!("{prefix}-code");
    let code_objects = format!("    $<TARGET_PROPERTY:{code},RECOMPILED_OBJECTS>\n");
    let objects = format!("{prefix}-recompiled");
    let native = format!("{prefix}-native");
    let module = format!("{prefix}-module");
    format!(
        "nwiiu_add_recompiled_code({code}\n{shards})\n\
         add_library({objects} OBJECT\n    \
             ${{CMAKE_CURRENT_LIST_DIR}}/registry.cpp\n\
         )\n\
         set_target_properties({objects} PROPERTIES POSITION_INDEPENDENT_CODE ON)\n\
         target_link_libraries({objects} PRIVATE nwiiu_recomp)\n\
         add_executable({native}\n    \
             ${{CMAKE_CURRENT_LIST_DIR}}/main.cpp\n    \
             $<TARGET_OBJECTS:{objects}>\n\
         {code_objects})\n\
         add_dependencies({native} {code})\n\
         find_package(SDL3 3.2 REQUIRED CONFIG)\n\
         target_link_libraries({native} PRIVATE nwiiu_recomp SDL3::SDL3)\n\
         add_library({module} SHARED\n    \
             ${{CMAKE_CURRENT_LIST_DIR}}/module.cpp\n    \
             $<TARGET_OBJECTS:{objects}>\n\
         {code_objects})\n\
         add_dependencies({module} {code})\n\
         set_target_properties({module} PROPERTIES OUTPUT_NAME {module})\n\
         target_link_libraries({module} PRIVATE nwiiu_recomp)\n"
    )
}
