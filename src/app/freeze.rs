//! `Freeze Track` in the app ([`crate::freeze`]): the track's render runs as an export does, behind the busy screen with
//! its progress and abort X, and its file and fingerprint then go on the channel as one undo step.

use super::HoneydewApp;
use crate::freeze::{self, FROZEN_FOLDER};
use crate::project_files::MESSAGE_TAG;
use crate::project_files::export::{Exporting, Job, NO_AUDIO_RATE};
use crate::sample_cache;
use crate::song::Frozen;
use crate::ui::main_menu::library::FORBIDDEN;
use crate::ui::views::{Nav, Overlay, SongEdit};

const NO_PLACE: &str = "The frozen track could not be saved.";
const NO_ROOM: &str = "This track is too long to freeze within the sample memory limit.";

/// A freeze under way: the channel's id, what its render will be named, and its file once rendered.
pub(super) struct Freezing {
    channel: i32,
    frozen: Frozen,
    bytes: Option<Vec<u8>>,
}

impl Freezing {
    pub(super) fn rendered(&self) -> bool {
        self.bytes.is_some()
    }
}

impl HoneydewApp {
    /// `Freeze Track`, `Freeze Again` and `Unfreeze Track` for channel `channel`, by what it is now.
    pub(super) fn toggle_freeze(&mut self, channel: usize, tick: u64) {
        if freeze::valid(&self.song, channel) {
            self.song.channels[channel].file.frozen = None;
            return self.song_edited(SongEdit::Final, tick);
        }
        if let Some(why) = freeze::refusal(&self.song, channel) {
            return self.freeze_message(why);
        }
        let Some(print) = freeze::print(&self.song, channel) else {
            return self.freeze_message(NO_PLACE);
        };
        if self.export.is_some() {
            return;
        }
        let rate = match self.song.sample_rate {
            0 => self.audio.sample_rate().unwrap_or(NO_AUDIO_RATE),
            rate => rate,
        };
        (self.audio.samples).load(&self.song, &sample_cache::reader(&self.files));
        let ch = &self.song.channels[channel];
        match Job::freeze(&self.song, &self.audio.samples, channel, rate) {
            Ok(job) => {
                let bad = |c: char| FORBIDDEN.contains(c) || c.is_control();
                let name: String = (ch.name.chars().take(60))
                    .map(|c| if bad(c) { '_' } else { c })
                    .collect();
                self.freezing = Some(Freezing {
                    channel: ch.id,
                    frozen: Frozen {
                        path: format!("{FROZEN_FOLDER}/{} {print:016x}.wav", name.trim()),
                        frames: 0,
                        rate,
                        print,
                    },
                    bytes: None,
                });
                self.navigate(Nav::Open(Overlay::Busy { title: job.title() }));
                self.export = Some(Exporting::new(job));
            }
            Err(error) => self.files.render_failed(&error),
        }
    }

    /// The freeze under way is rendered: `bytes` wait for [`Self::freeze_done`]. False (they are an export's) without
    /// one.
    pub(super) fn freeze_rendered(&mut self, bytes: &mut Vec<u8>) -> bool {
        let Some(freezing) = &mut self.freezing else {
            return false;
        };
        freezing.bytes = Some(std::mem::take(bytes));
        true
    }

    /// After the screens, each frame: a rendered freeze's file is written and the channel frozen, one undo step.
    /// Nothing is frozen when the channel went meanwhile, or when its render cannot be written or held in memory.
    pub(super) fn freeze_done(&mut self, tick: u64) {
        let Some(done) = self.freezing.take_if(|f| f.bytes.is_some()) else {
            return;
        };
        let (mut frozen, bytes) = (done.frozen, done.bytes.unwrap_or_default());
        frozen.frames = Job::frozen_frames(&bytes);
        let Some(at) = (self.song.channels.iter()).position(|c| c.id == done.channel) else {
            return;
        };
        let target = self.files.user_dir().map(|user| user.join(&frozen.path));
        let written = target.is_some_and(|path| self.files.write_user_file(&path, bytes).is_ok());
        if !written {
            return self.freeze_message(NO_PLACE);
        }
        let key = frozen.key();
        let before = self.song.channels[at].file.frozen.replace(frozen);
        self.audio.samples.forget(&key);
        (self.audio.samples).load_live(&self.song, &self.song, &sample_cache::reader(&self.files));
        if self.audio.samples.is_missing(&key) {
            self.song.channels[at].file.frozen = before;
            return self.freeze_message(NO_ROOM);
        }
        self.song_edited(SongEdit::Final, tick);
    }

    /// The ids of the channels that play their render: it is still theirs, and not missing.
    pub(super) fn frozen_now(&self) -> Vec<i32> {
        let mut ids = freeze::valid_ids(&self.song);
        ids.retain(|id| {
            let channel = self.song.channels.iter().find(|c| c.id == *id);
            let frozen = channel.and_then(|c| c.file.frozen.as_ref());
            frozen.is_some_and(|f| !self.audio.samples.is_missing(&f.key()))
        });
        ids
    }

    fn freeze_message(&mut self, line: &str) {
        self.navigate(Nav::Open(Overlay::Message {
            tag: MESSAGE_TAG,
            lines: vec![line.into()],
            confirm: None,
            extra: None,
        }));
    }
}
