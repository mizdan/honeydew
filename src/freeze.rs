//! `Freeze Track` (Honeydew's own): a channel plays a render of itself in place of its instruments and effects, which
//! then take no CPU.
//!
//! The song keeps the channel as it is; [`Frozen`] beside it names the render, a 32-bit float WAV in
//! [`FROZEN_FOLDER`], taken after the rack and before the strip: the Level, Pan, Mute, Solo and sends stay live. An
//! engine is built from [`view`], where a frozen channel is one audio clip.
//!
//! A render plays only while it still is what the channel would play ([`valid`]): the channel, the tempo and the time
//! signature are fingerprinted ([`print`]) as a save writes them. After any other edit, or with the file missing or
//! over the memory limit, the instruments and effects play; undone, the render plays again. The fingerprint is in the
//! file's name too, so that no other render is ever found under it. A plugin's own state is left out, as a plugin may
//! write the same state in other bytes: a change it makes to no param is not noticed.

use std::borrow::Cow;

use crate::flm::chunk::{ContentPath, ContentRoot};
use crate::sample_cache::{SampleCache, SampleKey};
use crate::song::{
    Channel, ChannelKind, ChannelParams, Frozen, Lane, LaneKind, ModuleInstance, Raw, SamplerSlot,
    Song, TEMPO_TARGET,
};

/// The user folder the renders go to.
pub const FROZEN_FOLDER: &str = "Frozen Tracks";

/// Why a channel cannot freeze: what [`refusal`] gives.
pub const TEMPO: &str = "A track cannot freeze while the tempo is automated.";
pub const INPUTS: &str = "This track takes audio, notes or modulation from another channel.";
pub const OUTPUTS: &str = "This track sends pads, notes or modulation to another channel.";
pub const MONITORING: &str = "Turn input monitoring off to freeze this track.";
const NOT_A_TRACK: &str = "This track cannot freeze.";

impl Frozen {
    /// The render's content path.
    pub fn content_path(&self) -> ContentPath {
        ContentPath::Shorthand {
            root: ContentRoot::User,
            relative: self.path.clone(),
        }
    }

    pub fn key(&self) -> SampleKey {
        SampleKey::File(self.content_path())
    }

    /// The slot that plays the render, at its own speed and level.
    pub fn slot(&self) -> SamplerSlot {
        let mut slot = SamplerSlot::default();
        slot.file.path = Some(self.content_path());
        slot
    }
}

/// The strip's params (Level, Pan, Mute, Solo), the MIDI CCs that set them (Volume, Balance, Pan) and the sends'.
fn of_strip(param: i32) -> bool {
    matches!(param, 0..=3 | 14 | 15 | 17 | 0x1000..)
}

/// `lane` automates the channel's strip, which a frozen channel keeps live.
fn strip_lane(lane: &Lane) -> bool {
    (lane.target).is_some_and(|t| t.instance_id == 0 && of_strip(t.param))
}

/// Why channel `index` cannot freeze, `None` when it can: its render has to be all it plays, and all it gives the
/// others beside its strip's output.
pub fn refusal(song: &Song, index: usize) -> Option<&'static str> {
    let ch = song.channels.get(index)?;
    if matches!(ch.kind, ChannelKind::Master | ChannelKind::EffectTrack) {
        return Some(NOT_A_TRACK);
    }
    let modulations = |c: &Channel| c.file.modulations.clone();
    let tempo = (song.master().lanes.iter())
        .any(|l| l.target == Some(TEMPO_TARGET) && !l.clips.is_empty())
        || (song.channels.iter().flat_map(modulations))
            .any(|m| m.channel == song.master().id && m.target == TEMPO_TARGET);
    if tempo {
        return Some(TEMPO);
    }
    if ch.kind == ChannelKind::AudioRecord && ch.file.input_monitoring {
        return Some(MONITORING);
    }
    let pads = |c: &Channel, to: &dyn Fn(i32) -> bool| {
        (c.drum_kit.iter().flat_map(|k| &k.slots)).any(|s| to(s.file.send_target))
    };
    let mut others = song.channels.iter().filter(|c| c.id != ch.id);
    let fed = others.any(|c| {
        c.file.sends.iter().any(|s| s.target_channel_id == ch.id)
            || (c.file.midi_sends.iter()).any(|s| s.enabled && s.target_channel_id == ch.id)
            || pads(c, &|to| to == ch.id)
            || (modulations(c).iter()).any(|m| {
                m.channel == ch.id && !(m.target.instance_id == 0 && of_strip(m.target.param))
            })
    });
    let keyed = |m: &ModuleInstance| m.key_source().is_some_and(|id| id != ch.id);
    if fed || ch.rack.modules.iter().any(keyed) {
        return Some(INPUTS);
    }
    let feeds = pads(ch, &|to| to >= 0 && to != ch.id)
        || ch.file.midi_sends.iter().any(|s| s.enabled)
        || (modulations(ch).iter())
            .any(|m| m.channel != ch.id || (m.target.instance_id == 0 && of_strip(m.target.param)));
    feeds.then_some(OUTPUTS)
}

/// The fingerprint of what channel `index`'s render depends on: the channel as a save writes it, but for its strip,
/// names and view, with the tempo and the time signature. `None` for a channel no save can write.
pub fn print(song: &Song, index: usize) -> Option<u64> {
    let mut ch = song.channels.get(index)?.clone();
    let id = std::mem::take(&mut ch.id);
    (ch.name, ch.hue, ch.zipped) = (String::new(), 0.0, false);
    ch.params.0[..4].fill(0.0);
    (ch.bus_id, ch.output_bus) = (-1, -1);
    ch.lanes.retain(|l| !strip_lane(l));
    for lane in &mut ch.lanes {
        lane.label.clear();
        (lane.hidden, lane.collapsed, lane.last_clip_id) = (false, false, 0);
        lane.file.custom_label.clear();
        lane.file.current_clip_id = 0;
        for clip in &mut lane.clips {
            clip.file.zoom = [0.0; 4];
        }
    }
    for module in &mut ch.rack.modules {
        module.minimized = false;
        if let Some(plugin) = &mut module.file.plugin {
            plugin.state = Default::default();
        }
    }
    let file = &mut ch.file;
    (file.frozen, file.view, file.guid) = (None, [0.0; 2], [0; 16]);
    (file.input_monitoring, file.record_armed) = (false, false);
    file.preset_name.clear();
    file.names = Raw::default();
    file.sends.clear();
    file.midi_sends.clear();
    file.midi_input = Default::default();
    for m in &mut file.modulations {
        if m.channel == id {
            m.channel = 0;
        }
    }
    let bytes = crate::flm::write::channel_bytes(&ch).ok()?;
    let time = [song.time_sig.subdivision, song.time_sig.beats_per_bar];
    let tempo = song.tempo_bpm.to_le_bytes();
    // FNV-1a, 64 bits.
    let all = bytes.iter().chain(&time).chain(&tempo);
    Some(all.fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    }))
}

/// Channel `index` is frozen, and its render still is what it would play.
pub fn valid(song: &Song, index: usize) -> bool {
    let frozen = song
        .channels
        .get(index)
        .and_then(|c| c.file.frozen.as_ref());
    frozen.is_some_and(|f| refusal(song, index).is_none() && print(song, index) == Some(f.print))
}

/// The ids of the channels whose render is [`valid`].
pub fn valid_ids(song: &Song) -> Vec<i32> {
    (song.channels.iter().enumerate())
        .filter(|&(index, _)| valid(song, index))
        .map(|(_, c)| c.id)
        .collect()
}

/// The song an engine plays for `song`: each channel whose render is [`valid`] and in `samples` holds one audio clip
/// of it, and its strip's automation.
pub fn view<'a>(song: &'a Song, samples: &SampleCache) -> Cow<'a, Song> {
    let mut view = Cow::Borrowed(song);
    for (index, channel) in song.channels.iter().enumerate() {
        let Some(frozen) = channel.file.frozen.as_ref() else {
            continue;
        };
        let slot = frozen.slot();
        if frozen.rate == 0 || !valid(song, index) || samples.pad_sample(&slot).is_none() {
            continue;
        }
        let beats = f64::from(frozen.frames) * song.tempo_bpm / (f64::from(frozen.rate) * 60.0);
        let mut lane = Lane::new(LaneKind::Audio);
        let clip = lane.add_clip(0, beats);
        clip.file.source_len_beats = beats;
        clip.file.sample = Some(Box::new(slot));
        let ch = &mut view.to_mut().channels[index];
        ch.lanes.retain(strip_lane);
        ch.lanes.insert(0, lane);
        ch.rack.modules.clear();
        ch.drum_kit = None;
        ch.file.modulations.clear();
        // The bend is in the render.
        ch.params.0[4] = ChannelParams::default().0[4];
    }
    view
}

/// `song` for the render of channel `index`: the channel, not frozen, alone.
pub(crate) fn alone(song: &Song, index: usize) -> Song {
    let mut song = song.clone();
    for (at, ch) in song.channels.iter_mut().enumerate() {
        ch.file.frozen = None;
        if at != index {
            ch.rack.modules.clear();
            ch.drum_kit = None;
            ch.lanes.iter_mut().for_each(|l| l.clips.clear());
        }
    }
    song
}

/// The sample file `key` was rewritten: the channels that play it are not frozen any more, as no fingerprint tells.
pub fn file_changed(song: &mut Song, key: &SampleKey) {
    for channel in &mut song.channels {
        if let Some(frozen) = channel.file.frozen.take() {
            let alone = Song {
                channels: vec![channel.clone()],
                ..Song::default()
            };
            if !SampleCache::referenced(&alone).contains(key) {
                channel.file.frozen = Some(frozen);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::song::{AutomationTarget, Event, MidiSend, Modulation, SendState, SynthKind};

    /// Channel 1 a MiniSynth with a note, channel 2 Drums; channel 1 frozen to a file nobody has.
    fn song() -> Song {
        let mut song = Song::default();
        song.add_channel(ChannelKind::Synth(SynthKind::MiniSynth));
        song.add_channel(ChannelKind::Drums);
        song.channels[1].lanes[0]
            .add_clip(0, 4.0)
            .events
            .push(Event::Note {
                pos: 0,
                len_beats: 1.0,
                key: 60,
                velocity: 200,
                pan: 127,
                slide: false,
            });
        let print = print(&song, 1).unwrap();
        song.channels[1].file.frozen = Some(Frozen {
            path: format!("{FROZEN_FOLDER}/x.wav"),
            frames: 44_100,
            rate: 44_100,
            print,
        });
        song
    }

    #[test]
    fn the_strip_names_and_view_leave_a_render_valid_and_any_other_edit_does_not() {
        let edited = |edit: &dyn Fn(&mut Song)| {
            let mut song = song();
            edit(&mut song);
            valid(&song, 1)
        };
        assert!(edited(&|_| ()));
        let strip = AutomationTarget {
            instance_id: 0,
            param: 0,
        };
        let kept: [&dyn Fn(&mut Song); 7] = [
            &|s| s.channels[1].params.0[..4].fill(0.3),
            &|s| s.channels[1].name = "Lead".into(),
            &|s| s.channels[1].file.sends[0].level = 0.1,
            &|s| {
                s.channels[1].add_automation_lane(strip).add_clip(0, 4.0);
            },
            &|s| s.channels[1].lanes[0].collapsed = true,
            &|s| s.channels[1].rack.modules[0].minimized = true,
            &|s| s.channels[2].rack.modules.clear(),
        ];
        for (n, edit) in kept.into_iter().enumerate() {
            assert!(edited(edit), "kept {n}");
        }
        let stale: [&dyn Fn(&mut Song); 7] = [
            &|s| s.channels[1].rack.modules[0].params[1] = 0.123,
            &|s| s.channels[1].lanes[0].clips[0].muted = true,
            &|s| s.channels[1].lanes[0].clips[0].events.clear(),
            &|s| s.channels[1].params.0[4] = 0.9,
            &|s| s.tempo_bpm += 1.0,
            &|s| {
                s.channels[1].rack.add(18);
            },
            &|s| s.channels[1].rack.modules[0].common.0[0] = 0.1,
        ];
        for (n, edit) in stale.into_iter().enumerate() {
            assert!(!edited(edit), "stale {n}");
        }
        // A clone plays the same.
        let mut song = song();
        let copy = song.clone_channel(1);
        assert!(valid(&song, 1) && valid(&song, copy));
    }

    #[test]
    fn a_missing_render_leaves_the_instruments_playing() {
        let song = song();
        assert!(matches!(
            view(&song, &SampleCache::default()),
            Cow::Borrowed(_)
        ));
    }

    /// Every template, read, saved and read again: the fingerprints hold, and so does the render's record.
    #[test]
    fn a_render_is_still_valid_in_a_saved_song() {
        use crate::ui::main_menu::SongLibrary;
        let factory = crate::content::factory();
        let folder = std::path::Path::new(crate::content::ROOT).join(crate::content::TEMPLATES);
        let mut songs = vec![song()];
        for entry in factory.list(Some(&folder)).unwrap() {
            songs.push(crate::flm::read(&factory.read(&entry.path).unwrap()).unwrap());
        }
        for (_, bytes) in crate::content::demo_songs() {
            songs.push(crate::flm::read(&bytes).unwrap());
        }
        assert!(songs.len() > 5);
        for mut song in songs {
            for index in 1..song.channels.len() {
                let print = print(&song, index).unwrap();
                song.channels[index].file.frozen = Some(Frozen {
                    path: "Frozen Tracks/a.wav".into(),
                    frames: 7,
                    rate: 48_000,
                    print,
                });
            }
            song.stamp_save("a");
            let again = crate::flm::read(&crate::flm::write(&song).unwrap()).unwrap();
            for (index, ch) in again.channels.iter().enumerate().skip(1) {
                assert_eq!(ch.file.frozen, song.channels[index].file.frozen);
                let now = print(&again, index);
                assert_eq!(now, ch.file.frozen.as_ref().map(|f| f.print), "{}", ch.name);
            }
        }
    }

    #[test]
    fn a_track_tied_to_another_or_to_an_automated_tempo_does_not_freeze() {
        let why = |edit: &dyn Fn(&mut Song)| {
            let mut song = song();
            edit(&mut song);
            assert_eq!(valid(&song, 1), refusal(&song, 1).is_none());
            refusal(&song, 1)
        };
        assert_eq!(why(&|_| ()), None);
        let midi = |to: i32| MidiSend {
            target_channel_id: to,
            enabled: true,
        };
        let to = |s: &Song, c: usize| s.channels[c].id;
        assert_eq!(
            why(&|s| {
                let id = to(s, 1);
                let send = SendState {
                    target_channel_id: id,
                    ..SendState::default()
                };
                s.channels[2].file.sends.push(send);
            }),
            Some(INPUTS)
        );
        assert_eq!(
            why(&|s| {
                let id = to(s, 1);
                s.channels[2].file.midi_sends.push(midi(id));
            }),
            Some(INPUTS)
        );
        assert_eq!(
            why(&|s| {
                let id = to(s, 2);
                s.channels[1].file.midi_sends.push(midi(id));
            }),
            Some(OUTPUTS)
        );
        assert_eq!(
            why(&|s| {
                let (channel, target) = (
                    to(s, 2),
                    AutomationTarget {
                        instance_id: 0,
                        param: 0,
                    },
                );
                (s.channels[1].file.modulations).push(Modulation {
                    modulator: 2,
                    channel,
                    target,
                });
            }),
            Some(OUTPUTS)
        );
        assert_eq!(
            why(&|s| {
                s.channels[0]
                    .add_automation_lane(TEMPO_TARGET)
                    .add_clip(0, 4.0);
            }),
            Some(TEMPO)
        );
        assert!(refusal(&song(), 0).is_some());
    }
}
