//! TopModel's bank, `Presets/TopModel/<Category>/<Name>.flmpst`: the presets its plugin carries
//! ([`honeydew_topmodel_plugin::presets`]), each a plugin module with the plugin's state. It lists no params: the module
//! takes the running plugin's once it has loaded the state ([`crate::plugins::load_preset_state`]).

use honeydew_topmodel_plugin::presets::{PRESETS as BANK, Preset};
use honeydew_topmodel_plugin::{CLAP_ID, NAME, VENDOR};

use super::{Entry, PRESET_EXT, PRESETS};
use crate::flm;
use crate::song::ModuleInstance;
use crate::song::plugin::{PLUGIN_INSTRUMENT, PluginRef};

fn module(preset: &Preset) -> ModuleInstance {
    let mut module = ModuleInstance::new(PLUGIN_INSTRUMENT, 0);
    module.file.preset_name = preset.name.into();
    module.file.plugin = Some(Box::new(PluginRef {
        format: "clap".into(),
        id: CLAP_ID.into(),
        name: NAME.into(),
        vendor: VENDOR.into(),
        state: preset.state().into(),
        ..PluginRef::default()
    }));
    module
}

pub(super) fn entries() -> impl Iterator<Item = Entry> {
    BANK.iter().map(|preset| {
        let (folder, category, name) = (NAME, preset.category, preset.name);
        Entry::new(
            format!("{PRESETS}/{folder}/{category}/{name}.{PRESET_EXT}"),
            move || flm::write_preset(&module(preset)).expect("a bank preset writes"),
        )
    })
}
