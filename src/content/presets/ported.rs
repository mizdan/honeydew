//! The banks of the plugins ported from other makers, built in: `Presets/TopModel/<Category>/<Name>.flmpst`,
//! `Presets/Electric Bass/<Name>.flmpst` and `Presets/Rustortion/<Name>.flmpst`. They are the presets the plugins carry, each a plugin module with the plugin's
//! state. It lists no params: the module takes the running plugin's once it has loaded the state
//! ([`crate::plugins::load_preset_state`]).

use super::{Entry, PRESET_EXT, PRESETS};
use crate::flm;
use crate::song::ModuleInstance;
use crate::song::plugin::{PLUGIN_EFFECT, PLUGIN_INSTRUMENT, PluginRef};

/// A plugin of ours: its module type, name, CLAP id and maker.
#[derive(Clone, Copy)]
struct Ported {
    module_type: u16,
    name: &'static str,
    id: &'static str,
    vendor: &'static str,
}

impl Ported {
    /// Its preset `name`, at `place` in its folder, which has `state`.
    fn entry(
        self,
        place: &str,
        name: &'static str,
        state: impl Fn() -> Vec<u8> + Send + Sync + 'static,
    ) -> Entry {
        Entry::new(
            format!("{PRESETS}/{}/{place}.{PRESET_EXT}", self.name),
            move || {
                let module = self.module(name, state());
                flm::write_preset(&module).expect("a bank preset writes")
            },
        )
    }

    fn module(self, preset: &str, state: Vec<u8>) -> ModuleInstance {
        let mut module = ModuleInstance::new(self.module_type, 0);
        module.file.preset_name = preset.into();
        module.file.plugin = Some(Box::new(PluginRef {
            format: "clap".into(),
            id: self.id.into(),
            name: self.name.into(),
            vendor: self.vendor.into(),
            state: state.into(),
            ..PluginRef::default()
        }));
        module
    }
}

pub(super) fn entries() -> impl Iterator<Item = Entry> {
    topmodel().chain(electric_bass()).chain(rustortion())
}

fn topmodel() -> impl Iterator<Item = Entry> {
    use honeydew_topmodel_plugin::{CLAP_ID, NAME, VENDOR, presets::PRESETS};
    let synth = Ported {
        module_type: PLUGIN_INSTRUMENT,
        name: NAME,
        id: CLAP_ID,
        vendor: VENDOR,
    };
    PRESETS.iter().map(move |p| {
        let place = format!("{}/{}", p.category, p.name);
        synth.entry(&place, p.name, || p.state())
    })
}

fn electric_bass() -> impl Iterator<Item = Entry> {
    use honeydew_electric_bass::{CLAP_ID, NAME, VENDOR, presets::PRESETS};
    let synth = Ported {
        module_type: PLUGIN_INSTRUMENT,
        name: NAME,
        id: CLAP_ID,
        vendor: VENDOR,
    };
    (PRESETS.iter()).map(move |p| synth.entry(p.name, p.name, || p.state()))
}

fn rustortion() -> impl Iterator<Item = Entry> {
    use honeydew_rustortion::{CLAP_ID, NAME, VENDOR, presets::PRESETS};
    let amp = Ported {
        module_type: PLUGIN_EFFECT,
        name: NAME,
        id: CLAP_ID,
        vendor: VENDOR,
    };
    (PRESETS.iter()).map(move |p| amp.entry(p.name, p.name, || p.state()))
}
