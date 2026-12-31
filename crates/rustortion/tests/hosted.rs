//! Rustortion in the CLAP host the app plays it in: what it does to a sound, its silence and its saved state.

use std::ffi::c_void;
use std::path::Path;
use std::sync::Arc;

use honeydew_rustortion::LINKED_CLAP_ENTRY;
use honeydew_rustortion::presets::PRESETS;
use honeydew_rustortion::settings::{P, SETTINGS};
use os_host::{Library, SharedPlugin};

const RATE: u32 = 48_000;

fn start() -> SharedPlugin {
    let entry = &raw const LINKED_CLAP_ENTRY as *const c_void;
    // SAFETY: the entry is a linked plugin's static CLAP entry table.
    let lib = unsafe { os_clap::Library::from_entry(entry, Path::new("")) }.unwrap();
    let lib: Arc<dyn Library> = lib;
    let id = lib.plugins()[0].id.clone();
    let plugin = lib.create(&id).unwrap();
    assert!(plugin.lock().unwrap().activate(RATE));
    plugin
}

/// What it makes of `seconds` of an A on the left and its octave on the right, from sample `from` on.
fn play(plugin: &SharedPlugin, from: usize, seconds: f32, level: f32) -> [Vec<f32>; 2] {
    let mut plugin = plugin.lock().unwrap();
    let tone = |hz: f32, i: usize| {
        level * (std::f32::consts::TAU * (hz * i as f32 / RATE as f32).fract()).sin()
    };
    let (mut left, mut right) = (Vec::new(), Vec::new());
    while left.len() < (seconds * RATE as f32) as usize {
        let at = from + left.len();
        let mut l: [f32; 256] = std::array::from_fn(|i| tone(110.0, at + i));
        let mut r: [f32; 256] = std::array::from_fn(|i| tone(220.0, at + i));
        plugin.process_fx(RATE, &mut l, &mut r);
        let peak = l.iter().chain(&r).fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(
            l.iter().chain(&r).all(|x| x.is_finite()) && peak < 40.0,
            "{peak}"
        );
        left.extend(l);
        right.extend(r);
    }
    [left, right]
}

fn set(plugin: &SharedPlugin, p: P, value: i32) {
    let mut plugin = plugin.lock().unwrap();
    let info = (0..plugin.param_count()).filter_map(|i| plugin.param_info(i));
    let id = info.map(|i| i.id).nth(p as usize).unwrap();
    let (lo, hi) = SETTINGS[p as usize].range;
    assert!(plugin.set_param(id, f64::from(value - lo) / f64::from(hi - lo)));
}

fn rms(sound: &[f32]) -> f32 {
    (sound.iter().map(|x| x * x).sum::<f32>() / sound.len() as f32).sqrt()
}

#[test]
fn every_preset_loads_sounds_and_falls_silent() {
    for preset in PRESETS {
        let plugin = start();
        assert!(plugin.lock().unwrap().load_state(&preset.state()));
        let [left, right] = play(&plugin, 0, 0.5, 0.3);
        assert_eq!(left, right, "{}: mono", preset.name);
        assert!(rms(&left[12_000..]) > 0.02, "{}", preset.name);
        play(&plugin, 0, 2.0, 0.0);
        let [left, _] = play(&plugin, 0, 0.1, 0.0);
        assert_eq!(rms(&left), 0.0, "{}", preset.name);
    }
}

#[test]
fn stereo_keeps_the_sides_apart() {
    let plugin = start();
    set(&plugin, P::Channels, 1);
    let [left, right] = play(&plugin, 0, 0.5, 0.3);
    // The octave alone repeats twice in one of the A's turns.
    let turn = RATE as usize / 110;
    let half_off = |x: &[f32]| {
        let part = &x[12_000..12_000 + 10 * turn];
        let moved = &x[12_000 + RATE as usize / 220..];
        let apart: Vec<f32> = part.iter().zip(moved).map(|(a, b)| a - b).collect();
        rms(&apart) / rms(part)
    };
    assert!(half_off(&left) > 0.5 && half_off(&right) < 0.2);
}

/// Turned to either end while it plays, nothing breaks.
#[test]
fn every_setting_turns_while_it_plays() {
    let plugin = start();
    let mut at = 0;
    for (k, s) in SETTINGS.iter().enumerate() {
        let id = plugin.lock().unwrap().param_info(k).unwrap().id;
        for value in [0.0, 1.0, 0.5] {
            assert!(plugin.lock().unwrap().set_param(id, value), "{}", s.id);
            play(&plugin, at, 0.03, 0.3);
            at += 1_536;
        }
    }
}

/// A broken sample from the module before it silences one block, not the rest of the song.
#[test]
fn it_gets_over_a_broken_sample() {
    let plugin = start();
    play(&plugin, 0, 0.1, 0.3);
    let (mut l, mut r) = ([f32::NAN; 256], [f32::INFINITY; 256]);
    plugin.lock().unwrap().process_fx(RATE, &mut l, &mut r);
    let [left, _] = play(&plugin, 0, 0.5, 0.3);
    assert!(rms(&left[12_000..]) > 0.02);
}

#[test]
fn a_saved_state_brings_every_setting_back() {
    let (a, b) = (start(), start());
    for (k, s) in SETTINGS.iter().enumerate() {
        let id = a.lock().unwrap().param_info(k).unwrap().id;
        let end = if s.start == s.range.1 { 0.0 } else { 1.0 };
        assert!(a.lock().unwrap().set_param(id, end), "{}", s.id);
    }
    play(&a, 0, 0.01, 0.0);
    let state = a.lock().unwrap().save_state().unwrap();
    assert!(b.lock().unwrap().load_state(&state));
    let values = |p: &SharedPlugin| -> Vec<Option<f64>> {
        let p = p.lock().unwrap();
        let ids = (0..p.param_count()).map(|i| p.param_info(i).unwrap().id);
        ids.map(|id| p.param_value(id)).collect()
    };
    let (sent, back, fresh) = (values(&a), values(&b), values(&start()));
    assert_eq!(sent.len(), SETTINGS.len());
    assert_eq!(sent, back);
    for ((s, new), old) in SETTINGS.iter().zip(&sent).zip(&fresh) {
        assert_ne!(new, old, "{}", s.id);
    }
}
