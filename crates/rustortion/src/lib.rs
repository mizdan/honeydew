//! Rustortion (<https://github.com/OpenSauce/rustortion>, by OpenSauce, MIT), a guitar and bass amp simulator, as one
//! of Honeydew's built-in plugins (`src/plugins/builtin.rs`): the [stages], the [engine] that runs them in a row at a
//! [higher rate](oversample), the [cabinets](cab), the [parameters](settings) and [presets], and the [editor](panel), in [pages](wide) on a phone
//! held sideways.
//!
//! It differs from the original in this: the stages come in one of three orders, not any; there is no echo, reverb,
//! tremolo, pitch shift, tuner or neural amp (NAM) model, most of which the rack has modules for; the oversampling
//! filters and the cabinets hardly delay the sound, as the host doesn't make up for a delay; it can be stereo; and
//! only the cabinets that may be passed on are here.
#![allow(semicolon_in_expressions_from_non_local_macros)]

pub mod cab;
pub mod engine;
mod fft;
pub mod filters;
pub mod oversample;
pub mod panel;
pub mod presets;
pub mod settings;
pub mod stages;
pub mod wide;

use std::num::NonZeroU32;
use std::sync::Arc;

use honeydew_paged_panel::PagedEditor;
use lemon_small_fx::Shared;
use lemon_small_fx::params::FxParams;
use nih_plug::prelude::*;

use engine::Engine;
use settings::Values;

pub const NAME: &str = "Rustortion";
pub const VENDOR: &str = "OpenSauce";
/// What songs and presets know it by.
pub const CLAP_ID: &str = "dev.daijro.honeydew.rustortion";

pub struct Rustortion {
    params: Arc<FxParams>,
    shared: Arc<Shared>,
    engine: Engine,
    rate: f32,
    /// The settings the engine has; none after it is made.
    set: Option<Values>,
}

const DEFAULT_RATE: f32 = 48_000.0;

impl Default for Rustortion {
    fn default() -> Self {
        Self {
            params: Arc::new(FxParams::new(&panel::SPEC)),
            shared: Arc::default(),
            engine: Engine::new(DEFAULT_RATE),
            rate: DEFAULT_RATE,
            set: None,
        }
    }
}

impl Rustortion {
    /// Brings the engine to the parameters.
    fn update(&mut self) {
        let v = Values(std::array::from_fn(|k| self.params.v(k)));
        if self.set.replace(v) != Some(v) {
            self.engine.set(&v.settings());
        }
    }
}

impl Plugin for Rustortion {
    const NAME: &'static str = NAME;
    const VENDOR: &'static str = VENDOR;
    const URL: &'static str = "https://github.com/OpenSauce/rustortion";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];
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
        }
        self.update();
        true
    }

    fn reset(&mut self) {
        self.engine.reset();
        self.update();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _: &mut AuxiliaryBuffers,
        _: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        self.update();
        let [left, right, ..] = buffer.as_slice() else {
            return ProcessStatus::Normal;
        };
        self.engine.process(left, right);
        if self.engine.rests() {
            ProcessStatus::Normal
        } else {
            ProcessStatus::KeepAlive
        }
    }
}

impl ClapPlugin for Rustortion {
    const CLAP_ID: &'static str = CLAP_ID;
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Rustortion's guitar and bass amp");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Distortion,
        ClapFeature::Stereo,
    ];
}

os_plugkit::linked_clap_entry!(Rustortion);
