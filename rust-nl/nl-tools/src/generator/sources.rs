//! The Rust and CMake files of a project.

use nl_analyzer::{GameConfig, WordRule};

const PROGRAM: &str = include_str!("templates/main.rs.in");

pub fn shard_name(index: usize) -> String {
    format!("block_{index:04}.rs")
}

/// A profile's text as a byte string literal, byte for byte.
fn bytes(value: &[u8]) -> String {
    format!("b\"{}\"", value.escape_ascii())
}

fn rule(rule: &WordRule) -> String {
    format!("(&{:?}, &{:?})", rule.path, rule.values)
}

fn list(entries: impl Iterator<Item = String>) -> String {
    let lines: String = entries.map(|entry| format!("\n        {entry},")).collect();
    if lines.is_empty() {
        return "&[]".to_string();
    }
    format!("&[{lines}\n    ]")
}

/// The profile's gates and hooks, so that the built program never has to find
/// the profile again.
fn profile(config: &GameConfig) -> String {
    let target = &config.target;
    let hooks = config
        .hle_hooks
        .iter()
        .map(|(address, name)| format!("(0x{address:08X}, {})", bytes(name)));
    let whole_code = config
        .whole_code
        .iter()
        .map(|(start, end)| format!("(0x{start:08X}, 0x{end:08X})"));
    format!(
        "const PROFILE: Profile = Profile {{\n    \
             product_code: {},\n    \
             title_id: {},\n    \
             title_version: {},\n    \
             sha256: {},\n    \
             entry_point: 0x{:08X},\n    \
             name: {},\n    \
             hooks: {},\n    \
             whole_code: {},\n    \
             sideways_remote: {},\n    \
             nunchuk: {},\n    \
             nunchuk_in_play: {},\n    \
             look_around: {},\n    \
             bow: {},\n    \
             lock_first: {},\n\
         }};\n",
        bytes(&target.product_code),
        bytes(&target.title_id),
        target.title_version,
        bytes(&target.sha256),
        target.entry_point,
        bytes(&target.name),
        list(hooks),
        list(whole_code),
        rule(&config.sideways_remote),
        rule(&config.nunchuk),
        rule(&config.nunchuk_in_play),
        rule(&config.look_around),
        rule(&config.bow),
        rule(&config.lock_first),
    )
}

/// The program's `main.rs`.
pub fn program(config: &GameConfig) -> Vec<u8> {
    PROGRAM
        .replace("@PROFILE@\n", &profile(config))
        .into_bytes()
}

/// The program's list of the functions that register its blocks.
pub fn shard_list(shard_count: usize) -> Vec<u8> {
    let name = |index| format!("register_recompiled_blocks_{index:04}");
    let declarations: String = (0..shard_count)
        .map(|index| format!("    fn {}(executor: *mut c_void);\n", name(index)))
        .collect();
    let entries: String = (0..shard_count)
        .map(|index| format!("    {},\n", name(index)))
        .collect();
    format!(
        "//! The files of recompiled code, each registering its blocks.\n\n\
         use std::ffi::c_void;\n\n\
         use nl_title::RegisterShard;\n\n\
         unsafe extern \"C-unwind\" {{\n{declarations}}}\n\n\
         pub const SHARDS: &[RegisterShard] = &[\n{entries}];\n"
    )
    .into_bytes()
}

pub fn cmake(shard_count: usize, prefix: &str) -> String {
    let shards: String = (0..shard_count)
        .map(|index| format!("    ${{CMAKE_CURRENT_LIST_DIR}}/{}\n", shard_name(index)))
        .collect();
    let code = format!("{prefix}-code");
    let native = format!("{prefix}-native");
    format!(
        "nwiiu_add_recompiled_code({code}\n{shards})\n\
         nwiiu_add_title_program({native} {code}\n    \
             ${{CMAKE_CURRENT_LIST_DIR}}/main.rs\n    \
             ${{CMAKE_CURRENT_LIST_DIR}}/registry.rs\n\
         )\n"
    )
}
