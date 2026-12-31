//! The Electric Bass in the CLAP host the app plays it in: its notes, bends and saved state.

use std::ffi::c_void;
use std::path::Path;
use std::sync::Arc;

use honeydew_electric_bass::LINKED_CLAP_ENTRY;
use honeydew_electric_bass::settings::{P, SETTINGS};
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

/// `seconds` of sound, left channel.
fn play(plugin: &SharedPlugin, seconds: f32) -> Vec<f32> {
    let mut plugin = plugin.lock().unwrap();
    let mut out = Vec::new();
    while out.len() < (seconds * RATE as f32) as usize {
        let (mut l, mut r) = ([0.0; 256], [0.0; 256]);
        plugin.process(RATE, &mut l, &mut r);
        assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.0));
        out.extend(l);
    }
    out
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

/// How strong `hz` is in `sound`.
fn strength(sound: &[f32], hz: f32) -> f32 {
    let turn = std::f32::consts::TAU * hz / RATE as f32;
    let (re, im) = (sound.iter().enumerate()).fold((0.0, 0.0), |(re, im), (i, x)| {
        let (sin, cos) = (turn * i as f32).sin_cos();
        (re + x * cos, im + x * sin)
    });
    re.hypot(im) / sound.len() as f32
}

#[test]
fn every_voice_the_host_starts_ends_for_it_too() {
    let plugin = start();
    set(&plugin, P::Release, 0);
    for strike in 0..3 {
        for key in [33, 40, 45] {
            plugin.lock().unwrap().note_on(0, key, 0.8);
        }
        let sound = play(&plugin, 0.1);
        assert!(rms(&sound) > 0.001, "strike {strike}");
        for key in [33, 40, 45] {
            plugin.lock().unwrap().note_off(0, key);
        }
    }
    play(&plugin, 1.0);
    assert_eq!(plugin.lock().unwrap().voices(), 0);
}

/// The host resends no controller after a reset (every stop and seek), so the plugin keeps them.
#[test]
fn a_reset_silences_but_keeps_the_controllers() {
    let plugin = start();
    // The wheel all the way up: two semitones.
    plugin.lock().unwrap().midi(0, [0xE0, 127, 127]);
    plugin.lock().unwrap().note_on(0, 57, 0.8);
    play(&plugin, 0.2);
    plugin.lock().unwrap().reset();
    assert_eq!(rms(&play(&plugin, 0.1)), 0.0);
    plugin.lock().unwrap().note_on(0, 57, 0.8);
    let sound = &play(&plugin, 1.0)[24_000..];
    let (bent, plain) = (strength(sound, 246.94), strength(sound, 220.0));
    assert!(bent > plain * 5.0, "{bent} {plain}");
}

#[test]
fn a_tuned_key_slides_alone_and_its_next_note_starts_in_tune() {
    let plugin = start();
    plugin.lock().unwrap().note_on(0, 57, 0.8);
    play(&plugin, 0.1);
    plugin.lock().unwrap().tune(0, 57, 12.0);
    let slid = &play(&plugin, 1.0)[24_000..];
    let (high, low) = (strength(slid, 440.0), strength(slid, 220.0));
    assert!(high > low * 5.0, "{high} {low}");
    plugin.lock().unwrap().note_on(0, 57, 0.8);
    let next = &play(&plugin, 1.0)[24_000..];
    assert!(strength(next, 220.0) > low * 5.0);
}

#[test]
fn a_saved_state_brings_every_setting_back() {
    let (a, b) = (start(), start());
    for (k, s) in SETTINGS.iter().enumerate() {
        let id = a.lock().unwrap().param_info(k).unwrap().id;
        let end = if s.start == s.range.1 { 0.0 } else { 1.0 };
        assert!(a.lock().unwrap().set_param(id, end), "{}", s.id);
    }
    play(&a, 0.01);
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
