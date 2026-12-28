use nl_guest::testing::{BASE, Game};
use nl_guest::{Fault, Library};

use crate::{TICKS_PER_SECOND, alarm, microphone};

#[test]
fn the_microphone_wraps_and_drops_the_oldest_samples() {
    let (mut game, mut microphone) = (Game::default(), microphone::library());
    let (ring, status, samples) = (BASE, BASE + 0x40, BASE + 0x100);
    game.set_word(ring, 100);
    game.set_word(ring + 4, samples);
    game.bytes(samples, 202).fill(0xFF);
    assert_eq!(
        game.call(&mut microphone, "MICOpen", &[0]),
        Ok(-7_i32 as u32)
    );
    assert_eq!(
        game.call(&mut microphone, "MICInit", &[0, 0, ring, 0]),
        Ok(0)
    );
    assert_eq!(game.call(&mut microphone, "MICOpen", &[0]), Ok(0));
    let mut after = |ticks, consumed| {
        game.clock.ticks = ticks;
        game.call(&mut microphone, "MICSetDataConsumed", &[0, consumed])
            .unwrap();
        game.call(&mut microphone, "MICGetStatus", &[0, status])
            .unwrap();
        (
            game.word(status),
            game.word(status + 4),
            game.word(status + 8),
        )
    };
    assert_eq!(after(TICKS_PER_SECOND.div_ceil(500), 60), (7, 4, 60));
    assert_eq!(after(TICKS_PER_SECOND.div_ceil(250), 0), (7, 68, 60));
    assert_eq!(after(TICKS_PER_SECOND, 0), (7, 99, 1));
    assert!(game.bytes(samples, 200).iter().all(|&byte| byte == 0));
    assert_eq!(game.bytes(samples + 200, 2), [0xFF, 0xFF]);
}

#[test]
fn alarms_are_armed_and_cancelled() {
    let (mut game, mut alarms) = (Game::default(), alarm::library());
    let handler = 0x0200_0000;
    let refused = game.call(&mut alarms, "OSSetAlarm", &[BASE, 0, 0, 100, handler]);
    assert_eq!(refused, Err(Fault));

    game.clock.ticks = 1000;
    game.call(&mut alarms, "OSCreateAlarm", &[BASE]).unwrap();
    game.call(&mut alarms, "OSSetAlarm", &[BASE, 0, 0, 100, handler])
        .unwrap();
    assert_eq!(game.clock.alarms, [(BASE, 1100, 0, handler)]);
    assert_eq!((game.word(BASE + 0x1C), game.word(BASE + 0x3C)), (1100, 1));

    let periodic = [BASE, 0, 0, 0, 1, 2, handler];
    game.call(&mut alarms, "OSSetPeriodicAlarm", &periodic)
        .unwrap();
    let period = (1 << 32) + 2;
    assert_eq!(game.clock.alarms, [(BASE, 1000 + period, period, handler)]);

    assert_eq!(game.call(&mut alarms, "OSCancelAlarm", &[BASE]), Ok(1));
    assert_eq!(game.call(&mut alarms, "OSCancelAlarm", &[BASE]), Ok(0));
    assert_eq!(game.word(BASE + 0x3C), 0);
    assert_eq!(game.clock.woken, [BASE, BASE]);
}

#[test]
fn a_new_alarm_is_zeroed_around_its_tag() {
    const ALARM_BYTES: u32 = 0x58;
    const QUEUE_PARENT: u32 = 0x48;
    let (mut game, mut alarms) = (Game::default(), alarm::library());
    for offset in (0..ALARM_BYTES).step_by(4) {
        game.set_word(BASE + offset, 0xA5A5_A5A5);
    }
    game.call(&mut alarms, "OSCreateAlarm", &[BASE]).unwrap();
    for offset in (0..ALARM_BYTES).step_by(4) {
        let expected = match offset {
            0 => 0x614C_724D,
            QUEUE_PARENT => BASE,
            _ => 0,
        };
        assert_eq!(game.word(BASE + offset), expected, "{offset:#x}");
    }
}

#[test]
fn an_alarm_keeps_its_user_data() {
    let (mut game, mut alarms) = (Game::default(), alarm::library());
    game.call(&mut alarms, "OSCreateAlarm", &[BASE]).unwrap();
    game.call(&mut alarms, "OSSetAlarmUserData", &[BASE, 0xCAFE_0001])
        .unwrap();
    let data = game.call(&mut alarms, "OSGetAlarmUserData", &[BASE]);
    assert_eq!(data, Ok(0xCAFE_0001));
}

#[test]
fn a_periodic_alarm_takes_its_start_and_period_from_register_pairs() {
    let (mut game, mut alarms) = (Game::default(), alarm::library());
    game.call(&mut alarms, "OSCreateAlarm", &[BASE]).unwrap();
    let handler = 0x0200_0000;
    let arguments = [
        BASE,
        0,
        0x1122_3344,
        0x5566_7788,
        0x99AA_BBCC,
        0xDDEE_FF00,
        handler,
    ];
    let answer = game.call(&mut alarms, "OSSetPeriodicAlarm", &arguments);
    assert_eq!(answer, Ok(1));
    let words = [0x0C, 0x18, 0x1C, 0x28, 0x2C, 0x3C, 0x54].map(|at| game.word(BASE + at));
    let expected = [
        handler,
        0x1122_3344,
        0x5566_7788,
        0x99AA_BBCC,
        0xDDEE_FF00,
        1,
        0,
    ];
    assert_eq!(words, expected);
}

/// The state, the samples waiting and where the next is read.
fn microphone_counts(game: &mut Game, library: &mut impl Library, status: u32) -> [u32; 3] {
    game.call(library, "MICGetStatus", &[0, status]).unwrap();
    [0, 4, 8].map(|offset| game.word(status + offset))
}

#[test]
fn an_open_microphone_gives_silence_at_its_rate_until_closed() {
    const TIMER_TICKS: u64 = 248_625_000 / 4;
    const CAPACITY: u32 = 1000;
    let (mut game, mut microphone) = (Game::default(), microphone::library());
    let (ring, error, status, samples) = (BASE, BASE + 0x40, BASE + 0x80, BASE + 0x1000);
    game.set_word(ring, CAPACITY);
    game.set_word(ring + 4, samples);
    game.set_word(samples, 0x1234_5678);
    game.set_word(error, 0xFFFF_FFFF);
    let init = [0, 0, ring, error];
    assert_eq!(game.call(&mut microphone, "MICInit", &init), Ok(0));
    assert_eq!(game.word(error), 0);
    game.call(&mut microphone, "MICOpen", &[0]).unwrap();
    // The call that opens takes a tick of its own.
    game.clock.ticks += TIMER_TICKS / 100 + 1;
    assert_eq!(
        microphone_counts(&mut game, &mut microphone, status)[..2],
        [7, 320]
    );
    assert_eq!(game.word(samples), 0);
    game.call(&mut microphone, "MICSetDataConsumed", &[0, 300])
        .unwrap();
    assert_eq!(
        microphone_counts(&mut game, &mut microphone, status)[1..],
        [20, 300]
    );
    game.clock.ticks += TIMER_TICKS;
    assert_eq!(
        microphone_counts(&mut game, &mut microphone, status)[1],
        CAPACITY - 1
    );
    assert_eq!(game.call(&mut microphone, "MICClose", &[0]), Ok(0));
    let again = game.call(&mut microphone, "MICClose", &[0]);
    assert_eq!(again, Ok(-6_i32 as u32));
}

#[test]
fn a_ring_filled_exactly_drops_one_sample_and_can_be_emptied() {
    const STATE_GAIN: u32 = 1;
    let (mut game, mut microphone) = (Game::default(), microphone::library());
    let (ring, status, value, samples) = (BASE, BASE + 0x80, BASE + 0xC0, BASE + 0x1000);
    game.set_word(ring, 1000);
    game.set_word(ring + 4, samples);
    game.call(&mut microphone, "MICInit", &[0, 0, ring, 0])
        .unwrap();
    game.call(&mut microphone, "MICOpen", &[0]).unwrap();
    game.clock.ticks += TICKS_PER_SECOND.div_ceil(32);
    assert_eq!(
        microphone_counts(&mut game, &mut microphone, status)[1],
        999
    );
    let consumed = game.call(&mut microphone, "MICSetDataConsumed", &[0, 999]);
    assert_eq!(consumed, Ok(0));
    assert_eq!(microphone_counts(&mut game, &mut microphone, status)[1], 0);
    game.call(&mut microphone, "MICSetState", &[0, STATE_GAIN, 7])
        .unwrap();
    game.call(&mut microphone, "MICGetState", &[0, STATE_GAIN, value])
        .unwrap();
    assert_eq!(game.word(value), 7);
}
