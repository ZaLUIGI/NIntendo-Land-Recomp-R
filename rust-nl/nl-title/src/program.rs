//! The whole of a title's program: read the command line, load the RPX, run
//! the title and say why it stopped.

use std::io::{self, Write};
use std::panic::catch_unwind;

use nl_analyzer::{GameConfig, Target, load_rpx, make_execution_image};

use crate::SCHEDULER_QUANTUM;
use crate::fault::Failure;
use crate::hooks::{NativeThunk, find_native_hook};
use crate::options::{Options, parse_options};
use crate::report::{Category, ExecutionStop, format_stop, format_trace};
use crate::system_font;
use crate::title::{RegisterShard, Title, TitleConfig, WordRule};

/// The instructions between two looks at the windows' events.
const WINDOW_SLICE: u64 = 1_000_000;
const EXIT_INPUT_ERROR: i32 = 2;
const EXIT_STOPPED: i32 = 3;
const EXIT_PANIC: i32 = 101;

/// The profile a program was recompiled with, so that it never has to find it
/// again.
pub struct Profile {
    pub product_code: &'static [u8],
    pub title_id: &'static [u8],
    pub title_version: u32,
    pub sha256: &'static [u8],
    pub entry_point: u32,
    pub name: &'static [u8],
    pub hooks: &'static [(u32, &'static [u8])],
    pub whole_code: &'static [(u32, u32)],
    pub sideways_remote: WordRule<'static>,
    pub nunchuk: WordRule<'static>,
    pub nunchuk_in_play: WordRule<'static>,
    pub look_around: WordRule<'static>,
    pub bow: WordRule<'static>,
    pub lock_first: WordRule<'static>,
}

impl Profile {
    fn target(&self) -> Target {
        Target {
            product_code: self.product_code.to_vec(),
            title_id: self.title_id.to_vec(),
            title_version: self.title_version,
            sha256: self.sha256.to_vec(),
            entry_point: self.entry_point,
            name: self.name.to_vec(),
        }
    }
}

/// The hook a block of recompiled code was made for.
pub fn recompiled_hook(profile: &Profile, address: u32) -> Option<NativeThunk> {
    // The host's differential check replays each block on its interpreter,
    // which knows nothing of hooks.
    if std::env::var_os("NWIIU_DIFF").is_some() {
        return None;
    }
    let (_, name) = profile.hooks.iter().find(|(at, _)| *at == address)?;
    find_native_hook(name)
}

/// Loads the program's RPX and puts the title together around it.
pub fn load(
    profile: &Profile,
    options: &Options,
    shards: &[RegisterShard],
) -> Result<Title, Failure> {
    load_parts(
        profile.target(),
        options,
        profile.hooks,
        profile.whole_code,
        [
            profile.sideways_remote,
            profile.nunchuk,
            profile.nunchuk_in_play,
            profile.look_around,
            profile.bow,
            profile.lock_first,
        ],
        shards,
    )
}

/// Loads an uncompiled title using a parsed profile configuration.
pub fn load_config(config: &GameConfig, options: &Options) -> Result<Title, Failure> {
    let hooks: Vec<(u32, &[u8])> = config
        .hle_hooks
        .iter()
        .map(|(address, name)| (*address, name.as_slice()))
        .collect();
    let whole_code: Vec<(u32, u32)> = config
        .whole_code
        .iter()
        .map(|(&start, &end)| (start, end))
        .collect();
    let rules = [
        &config.sideways_remote,
        &config.nunchuk,
        &config.nunchuk_in_play,
        &config.look_around,
        &config.bow,
        &config.lock_first,
    ];
    load_parts(
        config.target.clone(),
        options,
        &hooks,
        &whole_code,
        rules.map(|rule| (rule.path.as_slice(), rule.values.as_slice())),
        &[],
    )
}

fn load_parts(
    target: Target,
    options: &Options,
    hooks: &[(u32, &[u8])],
    whole_code: &[(u32, u32)],
    [
        sideways_remote,
        nunchuk,
        nunchuk_in_play,
        look_around,
        bow,
        lock_first,
    ]: [WordRule; 6],
    shards: &[RegisterShard],
) -> Result<Title, Failure> {
    let refused = |error: nl_analyzer::Error| Failure::Error(error.to_string());
    let rpx = load_rpx(&options.input, target).map_err(refused)?;
    let mut image = make_execution_image(&rpx).map_err(refused)?;
    image
        .memory
        .use_flat_space()
        .map_err(|error| Failure::Error(error.message.to_string_lossy().into_owned()))?;
    let shared_font = options.shared_font.clone().or_else(system_font::find);
    let config = TitleConfig {
        title_root: &options.title_root,
        save_root: options.save_root.as_deref(),
        shared_font: shared_font.as_deref(),
        hooks,
        whole_code,
        sideways_remote,
        nunchuk,
        nunchuk_in_play,
        look_around,
        bow,
        lock_first,
    };
    let title = Title::new(image, &config)?;
    // SAFETY: the program passes the functions of its recompiled blocks.
    unsafe { title.register(shards) };
    title.set_trace(options.trace);
    Ok(title)
}

/// Runs with windows until the title stops or a window is closed, which the
/// second value says.
fn run_in_windows(title: &mut Title, options: &Options) -> Result<(ExecutionStop, bool), Failure> {
    let shader_pack = options
        .shader_pack
        .as_deref()
        .ok_or_else(|| Failure::Error("--window needs --shader-pack <file>".to_owned()))?;
    let name = options.input.file_stem().unwrap_or_default();
    title.open_display(shader_pack, &options.title_root, name.as_encoded_bytes())?;
    let mut stop = ExecutionStop::default();
    let mut executed = 0;
    let mut closed = false;
    while executed < options.max_instructions && !closed {
        if title.menu_open() {
            std::thread::sleep(std::time::Duration::from_millis(16));
            closed = !title.pump_events()?;
            continue;
        }
        let budget = WINDOW_SLICE.min(options.max_instructions - executed);
        stop = title.run(budget, SCHEDULER_QUANTUM)?;
        executed += stop.instruction_count;
        closed = !title.pump_events()?;
        if stop.category != Category::InstructionBudget {
            break;
        }
    }
    stop.instruction_count = executed;
    Ok((stop, closed))
}

/// Recompiled code uses the instructions of the `x86-64-v3` level.
fn check_processor() -> Result<(), Failure> {
    #[cfg(target_arch = "x86_64")]
    if !(is_x86_feature_detected!("avx2")
        && is_x86_feature_detected!("bmi2")
        && is_x86_feature_detected!("fma")
        && is_x86_feature_detected!("lzcnt")
        && is_x86_feature_detected!("movbe"))
    {
        return Err(Failure::Error(
            "this program needs a processor with AVX2".to_owned(),
        ));
    }
    Ok(())
}

fn run_title(profile: &Profile, shards: &[RegisterShard]) -> Result<i32, Failure> {
    let options = parse_options(std::env::args_os().skip(1)).map_err(Failure::Error)?;
    check_processor()?;
    let mut title = load(profile, &options, shards)?;
    let mut output = io::stdout().lock();
    let (stop, closed) = if options.window {
        let ran = run_in_windows(&mut title, &options)?;
        // A lost output must not change how the program ends.
        let _ = output.write_all(title.summary().as_bytes());
        ran
    } else {
        let stop = title.run(options.max_instructions, SCHEDULER_QUANTUM)?;
        (stop, false)
    };
    let _ = output.write_all(&format_stop(&stop));
    let _ = writeln!(output, "Native dispatches: {}", title.dispatch_count());
    let _ = writeln!(output, "Native fallbacks: {}", title.fallback_count());
    let _ = output.flush();
    if options.trace {
        let _ = io::stderr().write_all(&format_trace(&stop));
    }
    let exited = closed || stop.category == Category::GuestExit;
    Ok(if exited { 0 } else { EXIT_STOPPED })
}

/// Runs an uncompiled title using a parsed profile configuration.
pub fn run_config(config: &GameConfig, options: &Options) -> i32 {
    let code = catch_unwind(|| match run_loaded(config, options) {
        Ok(code) => code,
        Err(failure) => {
            eprintln!("INPUT ERROR: {}", failure.message());
            EXIT_INPUT_ERROR
        }
    });
    let _ = io::stdout().flush();
    code.unwrap_or(EXIT_PANIC)
}

fn run_loaded(config: &GameConfig, options: &Options) -> Result<i32, Failure> {
    let mut title = load_config(config, options)?;
    let mut output = io::stdout().lock();
    let (stop, closed) = if options.window {
        let ran = run_in_windows(&mut title, options)?;
        let _ = output.write_all(title.summary().as_bytes());
        ran
    } else {
        let stop = title.run(options.max_instructions, SCHEDULER_QUANTUM)?;
        (stop, false)
    };
    let _ = output.write_all(&format_stop(&stop));
    let _ = output.flush();
    if options.trace {
        let _ = io::stderr().write_all(&format_trace(&stop));
    }
    let exited = closed || stop.category == Category::GuestExit;
    Ok(if exited { 0 } else { EXIT_STOPPED })
}

/// What a program's `main` does. It returns the exit code.
pub fn run(profile: &Profile, shards: &[RegisterShard]) -> i32 {
    let code = catch_unwind(|| match run_title(profile, shards) {
        Ok(code) => code,
        Err(failure) => {
            eprintln!("INPUT ERROR: {}", failure.message());
            EXIT_INPUT_ERROR
        }
    });
    // The program's `main` is not Rust's own, so nothing else flushes.
    let _ = io::stdout().flush();
    code.unwrap_or(EXIT_PANIC)
}
