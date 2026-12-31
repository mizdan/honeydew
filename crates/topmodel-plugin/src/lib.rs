//! TopModel, mtyas's physical modelling synth (<https://github.com/mtyas/TopModel>), as one of Honeydew's built-in
//! plugins (`src/plugins/builtin.rs`): its [parameters](settings), its [editor](panel), in [pages](wide) on a phone held sideways, and the host's notes and MIDI
//! over the engine, [`honeydew_topmodel`].
//!
//! It plays the pedals itself (CC 64 sustain, half way too; 66 sostenuto; 67 soft), as lifted dampers let the strings
//! ring together. The mod wheel (CC 1) is vibrato, and aftertouch bows harder.
#![allow(semicolon_in_expressions_from_non_local_macros)]

pub mod panel;
pub mod presets;
pub mod settings;
pub mod wide;

use std::num::NonZeroU32;
use std::sync::Arc;

use honeydew_paged_panel::PagedEditor;
use honeydew_topmodel::{Engine, NoteSettings};
use lemon_small_fx::Shared;
use lemon_small_fx::params::FxParams;
use nih_plug::prelude::*;

use settings::{P, Values};

pub const NAME: &str = "TopModel";
pub const VENDOR: &str = "mtyas";
/// What songs and presets know it by.
pub const CLAP_ID: &str = "dev.daijro.honeydew.topmodel";

/// What the host's controllers are at. Kept through a reset: the host sends a controller only when it moves.
#[derive(Clone, Copy, Default)]
struct Controllers {
    /// The pitch wheel, -1..=1.
    wheel: f32,
    pressure: f32,
    sustain: f32,
    sostenuto: bool,
    soft: bool,
}

pub struct TopModel {
    params: Arc<FxParams>,
    shared: Arc<Shared>,
    engine: Engine,
    rate: f32,
    controllers: Controllers,
    /// The settings the engine has (none after it is made), and what a note struck now sounds like.
    set: Option<Values>,
    note: NoteSettings,
    /// The strikes of each key the host hasn't heard the end of.
    strikes: [u8; 128],
}

const DEFAULT_RATE: f32 = 48_000.0;

impl Default for TopModel {
    fn default() -> Self {
        Self {
            params: Arc::new(FxParams::new(&panel::SPEC)),
            shared: Arc::default(),
            engine: Engine::new(DEFAULT_RATE),
            rate: DEFAULT_RATE,
            controllers: Controllers::default(),
            set: None,
            note: NoteSettings::default(),
            strikes: [0; 128],
        }
    }
}

impl TopModel {
    /// Brings the engine to the parameters; what they set is worked out only when one moved.
    fn update(&mut self) -> Values {
        let v = Values(std::array::from_fn(|k| self.params.v(k)));
        let old = self.set.replace(v);
        if old == Some(v) {
            return v;
        }
        let moved = |of: &[P]| old.is_none_or(|o| of.iter().any(|&p| o.get(p) != v.get(p)));
        let engine = &mut self.engine;
        self.note = v.note();
        if moved(&[P::Voices]) {
            engine.set_polyphony(v.0[P::Voices as usize].max(1) as usize);
        }
        if moved(&[P::Roll, P::Strum]) {
            engine.set_playing(v.get(P::Roll), v.get(P::Strum) / 1000.0);
        }
        if moved(&[P::Body, P::BodySize, P::BodyResonance, P::BodyMix]) {
            let (size, ring, mix) = (P::BodySize, P::BodyResonance, P::BodyMix);
            engine.set_body(v.body(), v.get(size), v.get(ring), v.get(mix));
        }
        if moved(&[P::Preamp, P::PreampDrive, P::PreampTone, P::PreampLevel]) {
            let (drive, tone, level) = (P::PreampDrive, P::PreampTone, P::PreampLevel);
            engine.set_preamp(v.preamp(), v.get(drive), v.get(tone), v.get(level));
        }
        if moved(&[P::Morph]) {
            engine.set_morph(v.get(P::Morph));
        }
        if moved(&[P::BendRange]) {
            engine.set_pitch_bend(self.controllers.wheel * v.get(P::BendRange));
        }
        if moved(&[P::Aftertouch]) {
            engine.set_pressure(self.controllers.pressure * v.get(P::Aftertouch));
        }
        v
    }

    /// Gives an engine that forgot them the controllers.
    fn restore_controllers(&mut self, v: &Values) {
        let c = self.controllers;
        let damper = v.get(P::Damper);
        self.engine.set_pitch_bend(c.wheel * v.get(P::BendRange));
        (self.engine).set_pressure(c.pressure * v.get(P::Aftertouch));
        self.engine.set_sustain(c.sustain, damper);
        self.engine.set_soft_pedal(c.soft);
    }

    fn event(&mut self, event: NoteEvent<()>, v: &Values) {
        let damper = v.get(P::Damper);
        let engine = &mut self.engine;
        let c = &mut self.controllers;
        match event {
            NoteEvent::NoteOn { note, velocity, .. } => {
                let note = note.min(127);
                let strikes = &mut self.strikes[usize::from(note)];
                *strikes = strikes.saturating_add(1);
                engine.note_on(note, velocity.clamp(0.01, 1.0), &self.note);
            }
            NoteEvent::NoteOff { note, .. } => engine.note_off(note, damper),
            // Fully damped: as short as a string rings.
            NoteEvent::Choke { note, .. } => engine.note_off(note, 1.0),
            NoteEvent::PolyTuning { note, tuning, .. } => engine.tune(note, tuning),
            NoteEvent::MidiPitchBend { value, .. } => {
                c.wheel = value * 2.0 - 1.0;
                engine.set_pitch_bend(c.wheel * v.get(P::BendRange));
            }
            NoteEvent::MidiChannelPressure { pressure, .. } => {
                c.pressure = pressure;
                engine.set_pressure(pressure * v.get(P::Aftertouch));
            }
            NoteEvent::MidiCC { cc, value, .. } => match cc {
                1 => engine.set_mod_wheel(value),
                64 => {
                    c.sustain = value;
                    engine.set_sustain(value, damper);
                }
                66 if c.sostenuto != (value >= 0.5) => {
                    c.sostenuto = !c.sostenuto;
                    engine.set_sostenuto(c.sostenuto, damper);
                }
                67 => {
                    c.soft = value >= 0.5;
                    engine.set_soft_pedal(c.soft);
                }
                120 | 123 => {
                    engine.all_notes_off(damper);
                    self.restore_controllers(v);
                }
                _ => {}
            },
            _ => {}
        }
    }
}

impl Plugin for TopModel {
    const NAME: &'static str = NAME;
    const VENDOR: &'static str = VENDOR;
    const URL: &'static str = "https://github.com/mtyas/TopModel";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];
    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        let (params, shared) = (self.params.clone(), self.shared.clone());
        Some(Box::new(PagedEditor::new(
            &panel::SPEC,
            wide::laid_out,
            params,
            shared,
        )))
    }

    fn initialize(
        &mut self,
        _: &AudioIOLayout,
        config: &BufferConfig,
        _: &mut impl InitContext<Self>,
    ) -> bool {
        if config.sample_rate != self.rate {
            self.rate = config.sample_rate;
            self.engine = Engine::new(self.rate);
            self.set = None;
            let v = self.update();
            self.restore_controllers(&v);
        }
        true
    }

    fn reset(&mut self) {
        self.engine.reset();
        self.strikes = [0; 128];
        let v = self.update();
        self.restore_controllers(&v);
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _: &mut AuxiliaryBuffers,
        ctx: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let v = self.update();
        let level = v.get(P::Volume);
        let len = buffer.samples();
        let [left, right, ..] = buffer.as_slice() else {
            return ProcessStatus::Normal;
        };
        left.fill(0.0);
        right.fill(0.0);
        let mut at = 0;
        while let Some(event) = ctx.next_event() {
            let time = (event.timing() as usize).clamp(at, len);
            (self.engine).process(&mut left[at..time], &mut right[at..time], level);
            at = time;
            self.event(event, &v);
        }
        (self.engine).process(&mut left[at..len], &mut right[at..len], level);
        // The host slides and counts the notes until it hears that they ended, each strike of a key as its own.
        let sounding = self.engine.sounding();
        for (note, strikes) in (0u8..).zip(&mut self.strikes) {
            if sounding & (1 << note) != 0 {
                continue;
            }
            for _ in 0..std::mem::take(strikes) {
                ctx.send_event(NoteEvent::VoiceTerminated {
                    timing: (len as u32).saturating_sub(1),
                    voice_id: None,
                    channel: 0,
                    note,
                });
            }
        }
        if self.engine.rests() {
            ProcessStatus::Normal
        } else {
            ProcessStatus::KeepAlive
        }
    }
}

impl ClapPlugin for TopModel {
    const CLAP_ID: &'static str = CLAP_ID;
    const CLAP_DESCRIPTION: Option<&'static str> = Some("mtyas's physical modelling synth");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::Instrument,
        ClapFeature::Synthesizer,
        ClapFeature::Stereo,
    ];
}

os_plugkit::linked_clap_entry!(TopModel);
