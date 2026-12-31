//! Noteahead's Electric Bass (<https://github.com/juzzlin/Noteahead>, by Jussi Lind), a physical model of a
//! finger-played five-string bass, as one of Honeydew's built-in plugins (`src/plugins/builtin.rs`): the
//! [string](string) and what is [behind it](filters), the [left hand](engine), the [parameters](settings) and
//! [presets], and the [editor](panel), [laid out](wide) for a phone held
//! sideways.
//!
//! It differs from the original in this: notes struck together are a chord, not hammer-ons; the legato can be turned
//! off; a slide bends one note; partials bent past the sample rate's reach go silent; the output bends over near full
//! scale; and there is no pan, nor MIDI controllers for the knobs, as the channel and the host have their own.
//!
//! The mod wheel (CC 1) is finger vibrato. The host holds the sustain pedal's notes.
#![allow(semicolon_in_expressions_from_non_local_macros)]

pub mod engine;
pub mod filters;
pub mod panel;
pub mod presets;
pub mod settings;
pub mod string;
pub mod wide;

use std::num::NonZeroU32;
use std::sync::Arc;

use honeydew_paged_panel::PagedEditor;
use lemon_small_fx::Shared;
use lemon_small_fx::params::FxParams;
use nih_plug::prelude::*;

use engine::Engine;
use settings::Values;

pub const NAME: &str = "Electric Bass";
pub const VENDOR: &str = "Jussi Lind";
/// What songs and presets know it by.
pub const CLAP_ID: &str = "dev.daijro.honeydew.electric-bass";

pub struct ElectricBass {
    params: Arc<FxParams>,
    shared: Arc<Shared>,
    engine: Engine,
    rate: f32,
    /// The wheels, −1..=1 and 0..=1: the host sends one only when it moves, so a new engine gets them from here.
    wheel: f32,
    mod_wheel: f32,
    /// The settings the engine has; none after it is made.
    set: Option<Values>,
    /// The strikes of each key the host hasn't heard the end of.
    strikes: [u8; 128],
}

const DEFAULT_RATE: f32 = 48_000.0;

impl Default for ElectricBass {
    fn default() -> Self {
        Self {
            params: Arc::new(FxParams::new(&panel::SPEC)),
            shared: Arc::default(),
            engine: Engine::new(DEFAULT_RATE),
            rate: DEFAULT_RATE,
            wheel: 0.0,
            mod_wheel: 0.0,
            set: None,
            strikes: [0; 128],
        }
    }
}

impl ElectricBass {
    /// Brings the engine to the parameters.
    fn update(&mut self) {
        let v = Values(std::array::from_fn(|k| self.params.v(k)));
        if self.set.replace(v) != Some(v) {
            self.engine.set(&v.settings());
        }
    }

    fn event(&mut self, event: NoteEvent<()>) {
        let engine = &mut self.engine;
        match event {
            NoteEvent::NoteOn { note, velocity, .. } => {
                let note = note.min(127);
                let strikes = &mut self.strikes[usize::from(note)];
                *strikes = strikes.saturating_add(1);
                engine.note_on(note, velocity);
            }
            NoteEvent::NoteOff { note, .. } | NoteEvent::Choke { note, .. } => {
                engine.note_off(note);
            }
            NoteEvent::PolyTuning { note, tuning, .. } => engine.tune(note, f64::from(tuning)),
            NoteEvent::MidiPitchBend { value, .. } => {
                self.wheel = value * 2.0 - 1.0;
                engine.set_pitch_bend(f64::from(self.wheel));
            }
            NoteEvent::MidiCC { cc, value, .. } => match cc {
                1 => {
                    self.mod_wheel = value;
                    engine.set_mod_wheel(f64::from(value));
                }
                120 | 123 => engine.all_notes_off(),
                _ => {}
            },
            _ => {}
        }
    }
}

impl Plugin for ElectricBass {
    const NAME: &'static str = NAME;
    const VENDOR: &'static str = VENDOR;
    const URL: &'static str = "https://github.com/juzzlin/Noteahead";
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
            self.update();
            self.engine.set_pitch_bend(f64::from(self.wheel));
            self.engine.set_mod_wheel(f64::from(self.mod_wheel));
        }
        true
    }

    fn reset(&mut self) {
        self.engine.reset();
        self.strikes = [0; 128];
        self.update();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _: &mut AuxiliaryBuffers,
        ctx: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        self.update();
        let len = buffer.samples();
        let [left, right, ..] = buffer.as_slice() else {
            return ProcessStatus::Normal;
        };
        left.fill(0.0);
        right.fill(0.0);
        let mut at = 0;
        while let Some(event) = ctx.next_event() {
            let time = (event.timing() as usize).clamp(at, len);
            (self.engine).process(&mut left[at..time], &mut right[at..time]);
            at = time;
            self.event(event);
        }
        (self.engine).process(&mut left[at..len], &mut right[at..len]);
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

impl ClapPlugin for ElectricBass {
    const CLAP_ID: &'static str = CLAP_ID;
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Noteahead's physically modelled electric bass");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::Instrument,
        ClapFeature::Synthesizer,
        ClapFeature::Stereo,
    ];
}

os_plugkit::linked_clap_entry!(ElectricBass);
