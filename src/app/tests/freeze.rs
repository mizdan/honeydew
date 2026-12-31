//! `Freeze Track` in the app: the render behind the busy screen, the file, the header's snowflake, and what puts a
//! render out of date and back.

use super::*;
use crate::freeze::{FROZEN_FOLDER, valid};
use crate::song::Event;
use crate::ui::track_menu::TrackOp;

/// A rig with files in memory and a MiniSynth's note on channel 1.
fn rig() -> (Rig, MemFiles) {
    let mut rig = Rig::new();
    let mem = MemFiles::default();
    rig.app.files = ProjectFiles::with_provider(Box::new(mem.clone()));
    let mut song = Song::default();
    song.add_channel(ChannelKind::Synth(SynthKind::MiniSynth));
    let note = Event::Note {
        pos: 0,
        len_beats: 1.0,
        key: 69,
        velocity: 204,
        pan: 127,
        slide: false,
    };
    song.channels[1].lanes[0].add_clip(0, 2.0).events.push(note);
    rig.app.song = song;
    rig.app.song_edited(SongEdit::Replaced, 0);
    rig.frame(vec![]);
    (rig, mem)
}

fn freeze(rig: &mut Rig) {
    rig.app.track_op(1, 0, TrackOp::Freeze, 0);
    assert!(matches!(rig.overlays()[..], [Overlay::Busy { .. }]));
    for _ in 0..100_000 {
        if rig.app.export.is_none() {
            break;
        }
        rig.frame(vec![]);
    }
    rig.frame(vec![]);
}

/// The channels that play their render, and whether channel 1 is one by its header.
fn frozen(rig: &Rig) -> bool {
    rig.app.frozen == [rig.app.song.channels[1].id]
}

#[test]
fn a_track_freezes_goes_stale_with_an_edit_and_unfreezes() {
    let (mut rig, _mem) = rig();
    let before = rig.app.song.channels[1].clone();
    freeze(&mut rig);
    assert!(rig.overlays().is_empty(), "{:?}", rig.overlays());
    let file = rig.app.song.channels[1]
        .file
        .frozen
        .clone()
        .expect("frozen");
    assert!(file.path.starts_with(FROZEN_FOLDER) && file.frames > 20_000);
    let user = rig.app.files.user_dir().unwrap().join(&file.path);
    assert!(
        rig.app.files.read_user_file(&user).is_ok(),
        "the render is kept"
    );
    assert!(frozen(&rig) && valid(&rig.app.song, 1));
    // The track itself is as it was.
    let mut now = rig.app.song.channels[1].clone();
    now.file.frozen = None;
    assert_eq!(now, before);

    // A knob of the synth, no rebuild of its own: its instruments play again; back where it was, the render does.
    let was = rig.app.song.channels[1].rack.modules[0].params[1];
    rig.app.song.channels[1].rack.modules[0].params[1] = 0.111;
    rig.app.song_edited(SongEdit::ChannelParam, 0);
    assert!(!frozen(&rig));
    rig.app.song.channels[1].rack.modules[0].params[1] = was;
    rig.app.song_edited(SongEdit::ChannelParam, 0);
    assert!(frozen(&rig));
    // The Level leaves it frozen.
    rig.app.song.channels[1].params.0[0] = 0.4;
    rig.app.song_edited(SongEdit::ChannelParam, 0);
    assert!(frozen(&rig));

    // Unfrozen, and undone: frozen again.
    rig.app.track_op(1, 0, TrackOp::Freeze, 0);
    assert!(!frozen(&rig) && rig.app.song.channels[1].file.frozen.is_none());
    rig.frame(key_tap(egui::Key::Z, egui::Modifiers::COMMAND));
    rig.frame(vec![]);
    assert!(frozen(&rig));
}

#[test]
fn an_aborted_a_silent_and_a_refused_freeze_leave_the_track_alone() {
    let (mut rig, _mem) = rig();
    rig.app.track_op(1, 0, TrackOp::Freeze, 0);
    rig.app.export = None;
    rig.app.freezing = None;
    rig.app.nav.overlays.clear();
    assert!(rig.app.song.channels[1].file.frozen.is_none());

    rig.app.song.channels[1].lanes[0].clips[0].events.clear();
    rig.app.song_edited(SongEdit::Final, 0);
    freeze(&mut rig);
    assert!(rig.app.song.channels[1].file.frozen.is_none() && rig.app.freezing.is_none());
    assert!(matches!(rig.overlays()[..], [Overlay::Message { .. }]));
    rig.app.nav.overlays.clear();

    let tempo = crate::song::TEMPO_TARGET;
    rig.app.song.channels[0]
        .add_automation_lane(tempo)
        .add_clip(0, 4.0);
    rig.app.track_op(1, 0, TrackOp::Freeze, 0);
    assert!(rig.app.export.is_none());
    let Some(Overlay::Message { lines, .. }) = rig.app.nav.overlays.last() else {
        panic!("a message says why")
    };
    assert_eq!(lines, &[crate::freeze::TEMPO.to_owned()]);
}

/// A plugin instrument (TopModel) renders offline from its running instance, and no longer runs in the engine.
#[test]
fn a_plugin_track_freezes_and_its_plugin_rests() {
    use crate::audio_engine::SongAudioEngine;
    use honeydew_audio::device::AudioRenderer;
    let (mut rig, _mem) = rig();
    let channel = &mut rig.app.song.channels[1];
    let id = channel.id;
    channel.rack.modules.clear();
    let uid = crate::plugins::builtin::named("TopModel").uid;
    crate::plugins::add(&mut channel.rack, id, uid, 0).unwrap();
    let clip = &mut channel.lanes[0].clips[0];
    for key in [60, 64, 67, 72, 76, 79, 84] {
        clip.events.push(Event::Note {
            pos: 0,
            len_beats: 2.0,
            key,
            velocity: 204,
            pan: 127,
            slide: false,
        });
    }
    rig.app.song_edited(SongEdit::Final, 0);
    rig.frame(vec![]);
    // The loudest sample of a second, and how long it took.
    let play = |rig: &Rig| {
        let (song, samples) = (&rig.app.song, &rig.app.audio.samples);
        let build = || SongAudioEngine::with_samples(song, 44_100.0, samples).unwrap();
        let mut engine = crate::plugins::rendering(build);
        engine.play();
        let (mut out, mut peak) = (vec![0.0; 1024], 0.0_f32);
        let start = std::time::Instant::now();
        for _ in 0..86 {
            engine.render(&mut out, 2);
            peak = out.iter().fold(peak, |m, x| m.max(x.abs()));
        }
        (peak, start.elapsed())
    };
    let live = play(&rig);
    freeze(&mut rig);
    assert!(rig.overlays().is_empty() && frozen(&rig));
    let cold = play(&rig);
    println!("live {live:?}, frozen {cold:?}");
    assert!(
        live.0 > 0.02 && (cold.0 / live.0 - 1.0).abs() < 0.01,
        "{live:?} {cold:?}"
    );
    assert!(
        crate::freeze::view(&rig.app.song, &rig.app.audio.samples).channels[1]
            .rack
            .modules
            .is_empty()
    );
    // A save writes the plugin's state; the render is still its own.
    crate::plugins::store_states(&mut rig.app.song);
    assert!(valid(&rig.app.song, 1));
}
