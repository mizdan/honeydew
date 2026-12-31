//! The left hand, and what a host relies on whatever the settings.

use honeydew_electric_bass::engine::{Engine, Settings};
use honeydew_electric_bass::presets::PRESETS;
use honeydew_electric_bass::settings::{COUNT, SETTINGS, Values};

const RATE: f32 = 48_000.0;

fn play(engine: &mut Engine, seconds: f32) -> Vec<f32> {
    let mut left = vec![0.0; (seconds * RATE) as usize];
    let mut right = left.clone();
    engine.process(&mut left, &mut right);
    left
}

fn rms(sound: &[f32]) -> f32 {
    (sound.iter().map(|x| x * x).sum::<f32>() / sound.len() as f32).sqrt()
}

#[test]
fn a_note_takes_the_lowest_fret_and_a_repeated_one_its_own_string() {
    let mut e = Engine::new(RATE);
    for (key, string) in [
        (23, 0),
        (28, 1),
        (32, 1),
        (33, 2),
        (45, 4),
        (20, 0),
        (90, 4),
    ] {
        e.reset();
        e.note_on(key, 0.8);
        assert_eq!(e.string_of(key), Some(string), "{key}");
    }
    e.reset();
    e.note_on(38, 0.8);
    e.note_on(43, 0.8);
    e.note_off(38);
    play(&mut e, 0.01);
    e.note_on(38, 0.8);
    assert_eq!(e.string_of(38), Some(3));
}

#[test]
fn an_overlapping_note_is_hammered_on_and_pulls_off_to_the_one_under_it() {
    let mut e = Engine::new(RATE);
    e.note_on(38, 0.8);
    play(&mut e, 0.1);
    e.note_on(40, 0.8);
    assert_eq!((e.string_of(38), e.string_of(40)), (None, Some(3)));
    assert_eq!(e.sounding(), 1 << 38 | 1 << 40);
    e.note_off(40);
    assert_eq!((e.string_of(38), e.string_of(40)), (Some(3), None));
    // Out of the hand's reach: another string.
    e.note_on(45, 0.8);
    assert_eq!((e.string_of(38), e.string_of(45)), (Some(3), Some(4)));
}

#[test]
fn a_chord_or_an_overlap_without_legato_takes_a_string_each() {
    let mut e = Engine::new(RATE);
    for key in [36, 40, 43] {
        e.note_on(key, 0.8);
    }
    for key in [36, 40, 43] {
        assert!(e.string_of(key).is_some(), "{key}");
    }
    let mut e = Engine::new(RATE);
    e.set(&Settings {
        legato: false,
        ..Settings::default()
    });
    e.note_on(38, 0.8);
    play(&mut e, 0.1);
    e.note_on(40, 0.8);
    assert_eq!((e.string_of(38), e.string_of(40)), (Some(3), Some(2)));
}

#[test]
fn a_released_note_dies_and_the_engine_rests_and_wakes() {
    let mut e = Engine::new(RATE);
    assert!(e.rests());
    e.note_on(28, 1.0);
    let held = rms(&play(&mut e, 0.3));
    e.note_off(28);
    let after = play(&mut e, 0.5);
    assert!(rms(&after[20_000..]) < 1e-4 * held);
    play(&mut e, 1.5);
    assert!(e.rests() && e.sounding() == 0);
    e.note_on(28, 1.0);
    assert!(rms(&play(&mut e, 0.3)) > 0.9 * held);
}

/// At the same loudness, any two presets' sounds differ by at least a tenth.
#[test]
fn no_two_presets_sound_the_same() {
    let sounds: Vec<Vec<f32>> = (PRESETS.iter())
        .map(|p| {
            let mut e = Engine::new(RATE);
            e.set(&p.values().settings());
            e.note_on(33, 0.8);
            let sound = play(&mut e, 1.0);
            let level = rms(&sound);
            sound.iter().map(|x| x / level).collect()
        })
        .collect();
    for (i, a) in sounds.iter().enumerate() {
        for (j, b) in sounds[..i].iter().enumerate() {
            let apart: Vec<f32> = a.iter().zip(b).map(|(a, b)| a - b).collect();
            let apart = rms(&apart);
            let (a, b) = (PRESETS[i].name, PRESETS[j].name);
            println!("{apart:.3} {a} / {b}");
            assert!(apart > 0.1, "{a} and {b}: {apart}");
        }
    }
}

/// The knobs' ends in many mixes, wild bends and more keys than strings.
#[test]
fn any_setting_at_any_rate_stays_finite_and_bounded() {
    let mut seed = 1u32;
    let mut random = move |n: u32| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed % n
    };
    for round in 0..150 {
        let rate = [8_000.0, 22_050.0, 44_100.0, 96_000.0, 192_000.0][round % 5];
        let mut e = Engine::new(rate);
        let (mut left, mut right) = (vec![0.0f32; 700], vec![0.0f32; 700]);
        for _ in 0..30 {
            match random(6) {
                0 => {
                    let v: [i32; COUNT] = std::array::from_fn(|k| {
                        let (lo, hi) = SETTINGS[k].range;
                        [lo, hi, lo + random((hi - lo) as u32 + 1) as i32][random(3) as usize]
                    });
                    e.set(&Values(v).settings());
                }
                1 => e.set_pitch_bend(f64::from(random(3)) - 1.0),
                2 => e.set_mod_wheel(f64::from(random(2))),
                3 => e.note_off(random(128) as u8),
                4 => e.tune(random(128) as u8, f64::from(random(49)) - 24.0),
                _ => {}
            }
            e.note_on(random(128) as u8, random(101) as f32 / 100.0);
            left.fill(0.0);
            e.process(&mut left, &mut right);
            let peak = left.iter().fold(0.0f32, |a, x| a.max(x.abs()));
            assert!(left.iter().all(|x| x.is_finite()) && peak <= 1.0, "{peak}");
        }
    }
}
