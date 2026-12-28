//! Render state: what each setter keeps.

use nl_guest::testing::BASE;
use nl_guest::{Fault, NlAccess};

use super::{DATA, LIST, Title, Watched};
use crate::gpu_state::NlGx2State;

const DEFAULT_DEPTH_STENCIL: [u32; 13] = [1, 1, 1, 0, 0, 7, 2, 2, 2, 7, 2, 2, 2];
const DEFAULT_POLYGON_CONTROL: [u32; 9] = [0, 0, 0, 0, 2, 2, 0, 0, 0];
const DEFAULT_COLOR_CONTROL: [u32; 4] = [0xCC, 0, 0, 1];
const DEPTH_STENCIL: [u32; 13] = [1, 1, 3, 1, 1, 2, 3, 4, 5, 6, 7, 0, 1];

/// The words a setter kept, or nothing when it has not run.
fn kept<const N: usize>(scalar: &crate::gpu_state::NlGx2Scalar<N>) -> Vec<u32> {
    if scalar.valid {
        scalar.args.to_vec()
    } else {
        Vec::new()
    }
}

type Kept = fn(&NlGx2State) -> Vec<u32>;

#[test]
fn integer_setters_keep_their_arguments() {
    let cases: &[(&str, &[u32], Kept)] = &[
        (
            "GX2SetStencilMask",
            &[0xFF, 0xFF, 0, 0xA5, 0x5A, 0x7F],
            |s| kept(&s.stencil_mask),
        ),
        ("GX2SetColorControl", &[0xCC, 0xFF, 0, 1], |s| {
            kept(&s.color_control)
        }),
        (
            "GX2SetTargetChannelMasks",
            &[0xF, 1, 2, 3, 4, 5, 6, 7],
            |s| kept(&s.target_channel_masks),
        ),
        ("GX2SetAlphaToMask", &[1, 4], |s| kept(&s.alpha_to_mask)),
        ("GX2SetScissor", &[0, 0, 1920, 1080], |s| kept(&s.scissor)),
        ("GX2SetPrimitiveRestartIndex", &[0xFFFF], |s| {
            kept(&s.primitive_restart_index)
        }),
        (
            "GX2QueryBeginConditionalRender",
            &[0, 0x2F10_0000, 1, 0],
            |s| kept(&s.conditional_render),
        ),
        ("GX2SetTVScale", &[1920, 1080], |s| kept(&s.tv_scale)),
        ("GX2SetDRCScale", &[854, 480], |s| kept(&s.drc_scale)),
        ("GX2SetSwapInterval", &[2], |s| vec![s.swap_interval]),
        ("GX2SetTVEnable", &[1], |s| vec![u32::from(s.tv_enabled)]),
        ("GX2SetDRCEnable", &[1], |s| vec![u32::from(s.drc_enabled)]),
    ];
    for &(symbol, arguments, read) in cases {
        let mut title = Title::new();
        title.call(symbol, arguments).unwrap();
        let expected = if symbol.ends_with("Enable") {
            &[1]
        } else {
            arguments
        };
        assert_eq!(title.state(read), expected, "{symbol}");
    }
}

#[test]
fn float_setters_keep_single_precision_bits() {
    let cases: &[(&str, &[f32], Kept)] = &[
        ("GX2SetBlendConstantColor", &[0.25, 0.5, 0.75, 1.0], |s| {
            kept(&s.blend_constant)
        }),
        (
            "GX2SetViewport",
            &[0.0, 0.0, 1280.0, 720.0, 0.0, 1.0],
            |s| kept(&s.viewport),
        ),
        ("GX2SetTVGamma", &[2.2], |s| kept(&s.tv_gamma)),
        ("GX2SetDRCGamma", &[1.5], |s| kept(&s.drc_gamma)),
    ];
    for &(symbol, values, read) in cases {
        let mut title = Title::new();
        title.set_floats(values);
        title.call(symbol, &[]).unwrap();
        let expected: Vec<u32> = values.iter().map(|value| value.to_bits()).collect();
        assert_eq!(title.state(read), expected, "{symbol}");
    }
}

#[test]
fn alpha_test_takes_its_reference_from_a_float_register() {
    let mut title = Title::new();
    title.set_floats(&[0.625]);
    title.call("GX2SetAlphaTest", &[1, 6, 0xDEAD_BEEF]).unwrap();
    let alpha_test = title.state(|state| state.alpha_test.args);
    assert_eq!(alpha_test, [1, 6, 0.625f32.to_bits()]);
}

#[test]
fn blend_targets_keep_their_own_state() {
    let mut title = Title::new();
    let first = [3, 4, 5, 0, 1, 4, 5, 0];
    let second = [5, 1, 0, 4, 0, 1, 0, 4];
    title.call("GX2SetBlendControl", &first).unwrap();
    title.call("GX2SetBlendControl", &second).unwrap();
    title.state(|state| {
        assert_eq!(kept(&state.blend_controls[3]), first);
        assert_eq!(kept(&state.blend_controls[5]), second);
    });
}

#[test]
fn depth_stencil_control_reads_five_words_from_the_stack() {
    let mut title = Title::new();
    title.game.gpr[1] = DATA;
    title.set_words(DATA + 8, &DEPTH_STENCIL[8..]);
    title
        .call("GX2SetDepthStencilControl", &DEPTH_STENCIL[..8])
        .unwrap();
    assert_eq!(title.state(|s| kept(&s.depth_stencil)), DEPTH_STENCIL);
}

#[test]
fn unreadable_stack_arguments_leave_the_state() {
    let mut title = Title::new();
    title.game.gpr[1] = DATA;
    let mut watched = Watched {
        unmapped: std::iter::once(DATA + 12..DATA + 0x100).collect(),
        ..Watched::default()
    };
    let result = title.call_watched(&mut watched, "GX2SetDepthStencilControl", &[1; 8]);
    assert_eq!(result, Err(Fault));
    let refusal = watched.refusal();
    assert_eq!(
        (refusal.address, refusal.length, refusal.access),
        (DATA + 8, 20, NlAccess::Read)
    );
    assert!(!title.state(|state| state.depth_stencil.valid));
}

#[test]
fn stack_arguments_may_lie_in_read_only_memory() {
    let mut title = Title::new();
    title.game.gpr[1] = DATA - 8;
    title.set_words(DATA, &DEPTH_STENCIL[8..]);
    let mut watched = Watched {
        read_only: std::iter::once(BASE..BASE + 0x1_0000).collect(),
        ..Watched::default()
    };
    title
        .call_watched(
            &mut watched,
            "GX2SetDepthStencilControl",
            &DEPTH_STENCIL[..8],
        )
        .unwrap();
    assert_eq!(title.state(|s| kept(&s.depth_stencil)), DEPTH_STENCIL);
}

#[test]
fn cull_only_control_clears_the_rest_of_the_polygon_control() {
    let mut title = Title::new();
    title.game.gpr[1] = DATA;
    title.game.set_word(DATA + 8, 1);
    title.call("GX2SetPolygonControl", &[1; 8]).unwrap();
    title.call("GX2SetCullOnlyControl", &[0, 1, 0]).unwrap();
    let control = title.state(|state| kept(&state.polygon_control));
    assert_eq!(control, [0, 1, 0, 0, 0, 0, 0, 0, 0]);
}

#[test]
fn ending_conditional_rendering_drops_the_predicate() {
    let mut title = Title::new();
    title
        .call("GX2QueryBeginConditionalRender", &[0, DATA, 1, 0])
        .unwrap();
    title.call("GX2QueryEndConditionalRender", &[]).unwrap();
    assert!(!title.state(|state| state.conditional_render.valid));
}

#[test]
fn default_state_restores_every_modelled_register() {
    let mut title = Title::new();
    title.call("GX2SetPrimitiveRestartIndex", &[7]).unwrap();
    title.call("GX2SetCullOnlyControl", &[1, 1, 1]).unwrap();
    title.call("GX2SetDepthOnlyControl", &[1, 1, 1]).unwrap();
    title.call("GX2SetDefaultState", &[]).unwrap();
    title.state(|state| {
        assert_eq!(kept(&state.primitive_restart_index), [u32::MAX]);
        assert_eq!(kept(&state.polygon_control), DEFAULT_POLYGON_CONTROL);
        assert_eq!(kept(&state.depth_stencil), DEFAULT_DEPTH_STENCIL);
        assert_eq!(kept(&state.stencil_mask), [0xFF, 0xFF, 1, 0xFF, 0xFF, 1]);
        assert_eq!(kept(&state.color_control), DEFAULT_COLOR_CONTROL);
        assert_eq!(kept(&state.blend_constant), [0; 4]);
        assert_eq!(kept(&state.alpha_test), [0, 1, 0]);
        assert_eq!(kept(&state.target_channel_masks), [0xF; 8]);
        assert_eq!(kept(&state.alpha_to_mask), [0, 0]);
        for (target, blend) in state.blend_controls.iter().enumerate() {
            assert_eq!(kept(blend), [target as u32, 4, 5, 0, 1, 4, 5, 0]);
        }
    });
}

#[test]
fn gpu_time_converts_back_to_the_same_cpu_time() {
    let mut title = Title::new();
    title
        .call("GX2GPUTimeToCPUTime", &[0x1122_3344, 0x5566_7788])
        .unwrap();
    title.call("GX2CPUTimeToGPUTime", &[]).unwrap();
    assert_eq!(title.game.gpr[3..5], [0x1122_3344, 0x5566_7788]);
}

#[test]
fn recorded_setters_take_effect_when_the_list_is_called() {
    let mut title = Title::new();
    let names = [
        "GX2SetCullOnlyControl",
        "GX2SetDepthOnlyControl",
        "GX2SetTVGamma",
    ];
    let commands = names.map(|name| title.register(name));
    title
        .call("GX2BeginDisplayListEx", &[LIST, 0x200, 0])
        .unwrap();
    for (command, arguments) in commands.into_iter().zip([[1, 0, 1], [1, 1, 2], [0; 3]]) {
        title.game.gpr[3..6].copy_from_slice(&arguments);
        title.set_floats(&[0.5]);
        assert!(title.record(command));
    }
    let size = title.call("GX2EndDisplayList", &[]).unwrap();
    assert!(!title.state(|state| state.polygon_control.valid || state.tv_gamma.valid));
    title.replay(LIST, size);
    title.state(|state| {
        assert_eq!(kept(&state.polygon_control), [1, 0, 1, 0, 0, 0, 0, 0, 0]);
        assert_eq!(kept(&state.depth_stencil)[..3], [1, 1, 2]);
        assert_eq!(kept(&state.depth_stencil)[3..], [0; 10]);
        assert_eq!(kept(&state.tv_gamma), [0.5f32.to_bits()]);
    });
}

#[test]
fn register_structures_match_the_plain_setters() {
    let cases: [(&str, &[u32], &[u32], Kept); 6] = [
        (
            "GX2SetAlphaTestReg",
            &[8 | 4, 0x3F00_0000],
            &[1, 4, 0x3F00_0000],
            |s| kept(&s.alpha_test),
        ),
        (
            "GX2SetBlendConstantColorReg",
            &[1, 2, 3, 4],
            &[1, 2, 3, 4],
            |s| kept(&s.blend_constant),
        ),
        (
            "GX2SetBlendControlReg",
            &[
                2,
                4 | 1 << 5 | 5 << 8 | 6 << 16 | 2 << 21 | 7 << 24 | 1 << 29,
            ],
            &[2, 4, 5, 1, 1, 6, 7, 2],
            |s| kept(&s.blend_controls[2]),
        ),
        (
            "GX2SetColorControlReg",
            &[0xCC << 16 | 3 << 8 | 1 << 4 | 1 << 1],
            &[0xCC, 3, 1, 0],
            |s| kept(&s.color_control),
        ),
        (
            "GX2SetDepthStencilControlReg",
            &[1 | 1 << 1
                | 3 << 4
                | 1 << 7
                | 1 << 8
                | 2 << 11
                | 3 << 14
                | 4 << 17
                | 5 << 20
                | 6 << 23
                | 7 << 26
                | 1 << 29],
            &[1, 0, 3, 1, 1, 1, 3, 4, 2, 5, 7, 1, 6],
            |s| kept(&s.depth_stencil),
        ),
        (
            "GX2SetPolygonControlReg",
            &[1 << 1 | 1 << 2 | 1 << 3 | 2 << 5 | 1 << 8 | 1 << 12],
            &[1, 0, 1, 1, 2, 1, 0, 1, 0],
            |s| kept(&s.polygon_control),
        ),
    ];
    for (symbol, structure, expected, read) in cases {
        let mut title = Title::new();
        title.set_words(DATA, structure);
        title.call(symbol, &[DATA]).unwrap();
        assert_eq!(title.state(read), expected, "{symbol}");
    }
}

#[test]
fn blend_target_past_the_last_is_refused() {
    let mut title = Title::new();
    let arguments = [8, 4, 5, 0, 1, 4, 5, 0];
    assert_eq!(title.call("GX2SetBlendControl", &arguments), Err(Fault));
}
