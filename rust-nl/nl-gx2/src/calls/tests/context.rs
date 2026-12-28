//! Initialisation and context states.

use nl_guest::testing::BASE;
use nl_guest::{Fault, NlAccess};

use super::{DATA, Title, Watched};

const CONTEXT: u32 = BASE + 0x1_0000;
const OTHER_CONTEXT: u32 = CONTEXT + 0xA800;
const CONTEXT_BYTES: u32 = 0xA100;
const SHADOW_LIST_SIZE_OFFSET: u32 = 0x9804;
const SHADOW_LIST_OFFSET: u32 = 0x9E00;
const POOL: u32 = BASE + 0x8000;

fn with_contexts() -> Title {
    let mut title = Title::new();
    title.grow(0x3_0000);
    title
}

/// Writes `pairs` of attribute and value, and the terminator.
fn attributes(title: &mut Title, pairs: &[(u32, u32)]) {
    let words: Vec<u32> = pairs
        .iter()
        .flat_map(|&(id, value)| [id, value])
        .chain([0])
        .collect();
    title.set_words(DATA, &words);
}

#[test]
fn init_takes_its_settings_from_the_attributes() {
    let mut title = with_contexts();
    attributes(
        &mut title,
        &[
            (1, POOL),
            (2, 0x6000),
            (7, 3),
            (8, 0x1234_5678),
            (9, 2),
            (10, 7),
            (11, 0x1000),
        ],
    );
    title.call("GX2Init", &[DATA]).unwrap();
    title.state(|state| {
        assert_eq!(state.main_core_id, 1);
        assert_eq!(
            [state.command_buffer_base, state.command_buffer_size],
            [POOL, 0x5000]
        );
        assert_eq!(
            [state.app_io_stack_base, state.app_io_stack_size],
            [POOL + 0x5000, 0x1000]
        );
        assert_eq!(
            [state.argc, state.argv, state.profile_mode, state.toss_stage],
            [3, 0x1234_5678, 2, 7]
        );
        assert!(state.events_initialized && state.flip_callback_installed);
        assert!(state.command_buffer_pool_initialized);
        assert_eq!(
            state.depth_stencil.args,
            [1, 1, 1, 0, 0, 7, 2, 2, 2, 7, 2, 2, 2]
        );
    });
}

#[test]
fn init_refuses_an_attribute_list_that_runs_off_the_memory() {
    let mut title = Title::new();
    title.game.set_word(DATA, 1);
    let mut watched = Watched {
        unmapped: std::iter::once(DATA + 4..DATA + 0x100).collect(),
        ..Watched::default()
    };
    let result = title.call_watched(&mut watched, "GX2Init", &[DATA]);
    assert_eq!(result, Err(Fault));
    assert_eq!(watched.refusal().access, NlAccess::Read);
    assert!(!title.state(|state| state.initialized));
}

#[test]
fn init_needs_the_whole_command_pool_writable() {
    let mut title = with_contexts();
    attributes(&mut title, &[(1, POOL), (2, 0x6000), (11, 0x1000)]);
    let mut watched = Watched {
        read_only: std::iter::once(POOL..POOL + 0x6000).collect(),
        ..Watched::default()
    };
    let result = title.call_watched(&mut watched, "GX2Init", &[DATA]);
    assert_eq!(result, Err(Fault));
    let refusal = watched.refusal();
    assert_eq!(
        (refusal.address, refusal.length, refusal.access),
        (POOL, 0x6000, NlAccess::Write)
    );
    assert!(!title.state(|state| state.initialized));
}

#[test]
fn context_setup_writes_a_cleared_shadow_list() {
    let mut title = with_contexts();
    title.game.bytes(CONTEXT, CONTEXT_BYTES as usize).fill(0xA5);
    title.call("GX2SetupContextStateEx", &[CONTEXT, 0]).unwrap();
    let mut expected = vec![0; CONTEXT_BYTES as usize];
    let mut word = |offset: u32, value: u32| {
        expected[offset as usize..][..4].copy_from_slice(&value.to_be_bytes());
    };
    word(SHADOW_LIST_SIZE_OFFSET, 8);
    // The load-context record: opcode, length in words, address.
    word(SHADOW_LIST_OFFSET, 0x0001_0001);
    word(SHADOW_LIST_OFFSET + 4, CONTEXT);
    assert_eq!(title.game.bytes(CONTEXT, CONTEXT_BYTES as usize), expected);
    assert_eq!(title.state(|state| state.context_setup.args), [CONTEXT, 0]);
}

#[test]
fn context_setup_needs_the_whole_context_writable() {
    for gap in [
        (CONTEXT + 0x5000..CONTEXT + 0x5004, false),
        (CONTEXT + 0x5000..CONTEXT + CONTEXT_BYTES, true),
    ] {
        let mut title = with_contexts();
        title.game.set_word(CONTEXT, 0xA5A5_A5A5);
        let (range, read_only) = gap;
        let mut watched = Watched::default();
        if read_only {
            watched.read_only.push(range);
        } else {
            watched.unmapped.push(range);
        }
        let result = title.call_watched(&mut watched, "GX2SetupContextStateEx", &[CONTEXT, 0]);
        assert_eq!(result, Err(Fault));
        let refusal = watched.refusal();
        assert_eq!(
            (refusal.address, refusal.length, refusal.access),
            (CONTEXT, CONTEXT_BYTES, NlAccess::Write)
        );
        assert_eq!(title.game.word(CONTEXT), 0xA5A5_A5A5);
        assert!(!title.state(|state| state.context_setup.valid));
    }
}

#[test]
fn shadow_list_is_returned_with_its_recorded_size() {
    let mut title = with_contexts();
    title.game.set_word(CONTEXT + SHADOW_LIST_SIZE_OFFSET, 8);
    title.set_words(DATA, &[0xDEAD_BEEF; 2]);
    title
        .call("GX2GetContextStateDisplayList", &[CONTEXT, DATA, DATA + 4])
        .unwrap();
    assert_eq!(title.words(DATA), [CONTEXT + SHADOW_LIST_OFFSET, 8]);
    title
        .call("GX2GetContextStateDisplayList", &[CONTEXT, 0, 0])
        .unwrap();
}

#[test]
fn unmapped_shadow_list_output_is_refused() {
    let mut title = with_contexts();
    let mut watched = Watched {
        unmapped: std::iter::once(DATA..DATA + 4).collect(),
        ..Watched::default()
    };
    let arguments = [CONTEXT, DATA, DATA + 4];
    let result = title.call_watched(&mut watched, "GX2GetContextStateDisplayList", &arguments);
    assert_eq!(result, Err(Fault));
    let refusal = watched.refusal();
    assert_eq!((refusal.address, refusal.access), (DATA, NlAccess::Write));
    assert_eq!(title.game.word(DATA + 4), 0);
}

#[test]
fn null_context_stops_shadowing() {
    let mut title = with_contexts();
    title.call("GX2SetContextState", &[CONTEXT]).unwrap();
    assert_eq!(title.state(|state| state.context_state_address), CONTEXT);
    title.call("GX2SetContextState", &[0]).unwrap();
    assert_eq!(title.state(|state| state.context_state_address), 0);
}

#[test]
fn each_context_keeps_its_vertex_shader() {
    let mut title = with_contexts();
    let (first, second) = (DATA, DATA + 0x200);
    title.call("GX2SetupContextStateEx", &[CONTEXT, 0]).unwrap();
    title.call("GX2SetVertexShader", &[first]).unwrap();
    title
        .call("GX2SetupContextStateEx", &[OTHER_CONTEXT, 0])
        .unwrap();
    title.state(|state| {
        assert_eq!(state.vertex_shader_address, 0);
        assert_eq!(state.context_state_address, OTHER_CONTEXT);
    });
    title.call("GX2SetVertexShader", &[second]).unwrap();
    title.call("GX2SetContextState", &[CONTEXT]).unwrap();
    assert_eq!(title.state(|state| state.vertex_shader_address), first);
    title.call("GX2SetContextState", &[OTHER_CONTEXT]).unwrap();
    assert_eq!(title.state(|state| state.vertex_shader_address), second);
}

#[test]
fn unmapped_context_is_not_made_current() {
    let mut title = with_contexts();
    title.call("GX2SetupContextStateEx", &[CONTEXT, 0]).unwrap();
    assert_eq!(title.call("GX2SetContextState", &[4]), Err(Fault));
    assert_eq!(title.state(|state| state.context_state_address), CONTEXT);
}
