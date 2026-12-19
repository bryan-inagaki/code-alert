//! A sound of the person's own: dragged onto the pill or the open panel and given to a moment there
//! (Panel PN15), or added and removed in the Settings window (Settings ST3.8 to ST3.11).
//!
//! The front end says where the dragged file is and what was dropped. What the pill and the panel
//! show for it, whether the file is taken, and what it replaces are decided here.

use super::{Engine, Opened, PlaySound};
use crate::paths;
use crate::settings::{Settings, SOUND_MOMENTS};
use crate::sound::{self, Refusal};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::{Duration, Instant};

/// How long a sound is held over the closed pill before the panel opens under it.
const HOLD: Duration = Duration::from_millis(700);
/// How long a dragged file may be off the panel before it counts as gone: the window changes size
/// under the pointer when the panel opens.
const AWAY: Duration = Duration::from_millis(260);
/// How long a choice, with its "Undo", stays before the panel closes.
const SET: Duration = Duration::from_millis(3600);
/// How long the pill says why a file was not taken.
const REFUSED: Duration = Duration::from_millis(2400);
/// How long the Settings window says what came of adding or removing a sound.
const NOTE: Duration = Duration::from_secs(4);

/// The choice beside the moments that only keeps the sound, for later.
const KEEP: &str = "keep";

/// Where a sound that is being added stands.
#[derive(Clone, Debug)]
pub(super) enum NewSound {
    /// A file is over the pill, or one that cannot be taken is over the panel: what is said of it.
    Over { text: String, bad: bool, name: String, since: Instant, left: Option<Instant> },
    /// A sound is over the open panel, on the moment `hot` or on none.
    Aim { name: String, hot: Option<String>, left: Option<Instant> },
    /// It was let go and is kept as `id`; which moment it is for is asked.
    Choose { id: String, new: bool },
    /// It was given to `moment`, which played `was` before; `KEEP` only keeps it.
    Set { id: String, new: bool, moment: String, was: Option<String>, until: Instant },
    /// It was not taken.
    Refused { text: String, until: Instant },
}

/// A file to add, with how long the player says it plays, 0 when it cannot.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct SoundFile {
    pub path: String,
    pub seconds: f32,
}

/// What came of adding or removing a sound in the Settings window.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct SoundNote {
    pub text: String,
    pub bad: bool,
    /// The moment the sound was given to, to mark its row; empty for none.
    pub moment: String,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct MomentChoice {
    pub key: String,
    pub name: String,
    /// The sound it plays now.
    pub now: String,
    /// The dragged file is on it.
    pub hot: bool,
    /// It was chosen.
    pub on: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct NewSoundView {
    /// "over" and "refused" are one line under the pill; "aim", "choose" and "set" are the moments.
    pub state: &'static str,
    pub text: String,
    /// The line is about a file that is not taken.
    pub bad: bool,
    pub foot: String,
    /// The button at the bottom right: "Cancel" or "Undo"; none while the file is still held.
    pub back: String,
    /// The sound, to play it by; empty until it was let go.
    pub sound: String,
    pub moments: Vec<MomentChoice>,
}

fn moment_name(key: &str) -> Option<&'static str> {
    SOUND_MOMENTS.iter().find(|(k, ..)| *k == key).map(|(_, n, _)| *n)
}

/// A place the sound can be dropped on or given to: a moment, or `KEEP`.
fn is_choice(key: &str) -> bool {
    key == KEEP || moment_name(key).is_some()
}

fn refusal(name: &str, why: Refusal) -> String {
    let label = sound::label(name);
    match why {
        Refusal::NotSound => "Not added. Try an MP3, M4A or WAV.".to_string(),
        Refusal::WontPlay => format!("“{label}” won’t play. It may be damaged."),
        Refusal::TooLong => format!("“{label}” is too long. Use one under {} seconds.", sound::LONGEST),
        Refusal::NotSaved => format!("“{label}” could not be saved."),
    }
}

fn file_name(path: &str) -> String {
    Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

impl Engine {
    /// A sound dropped on the pill or the panel is taken: not in a picture, and not during setup.
    pub(super) fn takes_sounds(&self) -> bool {
        self.live && !self.setup_running()
    }

    /// The panel shows the moments a new sound can be given to.
    pub(super) fn choosing_moment(&self) -> bool {
        matches!(self.new_sound, Some(NewSound::Aim { .. } | NewSound::Choose { .. } | NewSound::Set { .. }))
    }

    fn open_for_sound(&mut self) {
        if !self.open {
            self.open = true;
            self.opened = Opened::Sound;
            self.kept = false;
            self.pin_until = None;
        }
        self.left_since = None;
        self.hover_since = None;
    }

    /// Done with the sound. A panel that opened for it closes, unless work finished meanwhile and is
    /// to be shown (PN3.7); any other goes on as it was.
    fn end_new_sound(&mut self, now: Instant) {
        self.new_sound = None;
        self.left_since = None;
        if self.open && self.opened == Opened::Sound {
            if self.pin_until.is_some_and(|t| now < t) {
                self.opened = Opened::Done;
            } else {
                self.open = false;
                self.pin_until = None;
            }
        }
    }

    /// A file is being dragged over the panel: on a moment, elsewhere on it, or no longer (an empty place).
    pub(super) fn drag_sound(&mut self, place: &str, name: &str, count: usize, now: Instant) {
        // One that was let go is settled first: its question and its "Undo" stay.
        if !self.takes_sounds() || matches!(self.new_sound, Some(NewSound::Choose { .. } | NewSound::Set { .. })) {
            return;
        }
        if place.is_empty() {
            if let Some(NewSound::Over { left, .. } | NewSound::Aim { left, .. }) = &mut self.new_sound {
                left.get_or_insert(now);
            }
            return;
        }
        let bad = if count > 1 {
            Some("One sound at a time")
        } else if !sound::is_sound_name(name) {
            Some("That isn’t a sound file")
        } else {
            None
        };
        let label = sound::label(name);
        self.hover_since = None;
        self.new_sound = Some(match (bad, self.open) {
            (Some(why), _) => NewSound::Over { text: why.to_string(), bad: true, name: name.to_string(), since: now, left: None },
            (None, true) => NewSound::Aim { name: label, hot: Some(place.to_string()).filter(|p| is_choice(p)), left: None },
            (None, false) => {
                // The hold goes on while the same file moves about on the pill.
                let since = match &self.new_sound {
                    Some(NewSound::Over { name: n, bad: false, since, .. }) if n == name => *since,
                    _ => now,
                };
                NewSound::Over { text: format!("Drop to add “{label}”"), bad: false, name: name.to_string(), since, left: None }
            }
        });
    }

    /// Files were let go on the panel.
    pub(super) fn drop_sound(&mut self, place: &str, path: &str, count: usize, seconds: f32, now: Instant) {
        // One that was let go is settled first: its question and its "Undo" stay.
        if !self.takes_sounds() || matches!(self.new_sound, Some(NewSound::Choose { .. } | NewSound::Set { .. })) {
            return;
        }
        let name = file_name(path);
        let taken = if count > 1 {
            Err("Not added. Drop one sound at a time.".to_string())
        } else {
            sound::add(&paths::sounds_dir(&self.home), Path::new(path), seconds).map_err(|why| refusal(&name, why))
        };
        match taken {
            Err(text) => self.new_sound = Some(NewSound::Refused { text, until: now + REFUSED }),
            Ok((id, new)) => {
                self.open_for_sound();
                self.new_sound = Some(NewSound::Choose { id, new });
                if is_choice(place) {
                    self.give_sound(place, now);
                }
            }
        }
    }

    /// A moment, or `KEEP`, was picked for the sound that was let go.
    pub(super) fn give_sound(&mut self, moment: &str, now: Instant) {
        let Some(NewSound::Choose { id, new }) = self.new_sound.clone() else { return };
        if !is_choice(moment) {
            return;
        }
        let was = self.use_sound(moment, &id);
        self.new_sound = Some(NewSound::Set { id, new, moment: moment.to_string(), was, until: now + SET });
    }

    /// Plays `id` once and, for a real moment, sets it there. Gives back what the moment had.
    fn use_sound(&mut self, moment: &str, id: &str) -> Option<String> {
        self.try_sound(id);
        moment_name(moment)?;
        let was = self.settings.sounds.insert(moment.to_string(), id.to_string());
        self.save_settings();
        was
    }

    /// Plays a sound by name at the set volume, whether or not sounds are on (PN10.6).
    pub(super) fn try_sound(&mut self, name: &str) {
        if let Some(file) = sound::sound_file(name, &paths::sounds_dir(&self.home)) {
            self.play.push(PlaySound { path: file.display().to_string(), volume: self.settings.volume.clamp(0.0, 1.0) });
        }
    }

    /// "Cancel" or "Undo": everything is as it was before the sound was let go.
    pub(super) fn take_sound_back(&mut self, now: Instant) {
        let (id, new) = match self.new_sound.clone() {
            Some(NewSound::Choose { id, new }) => (id, new),
            Some(NewSound::Set { id, new, moment, was, .. }) => {
                // Unless another sound was chosen for it since, in the Settings window.
                if self.settings.sounds.get(&moment) == Some(&id) {
                    match was {
                        Some(was) => self.settings.sounds.insert(moment, was),
                        None => self.settings.sounds.remove(&moment),
                    };
                    self.save_settings();
                }
                (id, new)
            }
            _ => return,
        };
        // The Settings window may have given it to a moment meanwhile, which must not fall silent.
        if new && !self.settings.sounds.values().any(|name| *name == id) {
            sound::remove(&paths::sounds_dir(&self.home), &id);
        }
        self.end_new_sound(now);
    }

    /// The panel is closed by hand: an unanswered question is cancelled, anything else stands.
    pub(super) fn dismiss_new_sound(&mut self, now: Instant) {
        match self.new_sound {
            Some(NewSound::Choose { .. }) => self.take_sound_back(now),
            Some(_) => self.end_new_sound(now),
            None => {}
        }
    }

    /// What passes with time: the hold over the pill, a file that went away, a choice that has been seen.
    pub(super) fn tick_new_sound(&mut self, now: Instant) {
        if self.sound_note.as_ref().is_some_and(|(_, until)| now >= *until) {
            self.sound_note = None;
        }
        if !self.live {
            return;
        }
        // Setup began, or the panel was closed some other way (going to a session).
        if !self.takes_sounds() || (self.choosing_moment() && !self.open) {
            self.new_sound = None;
        }
        let over = match &self.new_sound {
            Some(NewSound::Over { left: Some(t), .. } | NewSound::Aim { left: Some(t), .. }) => now.saturating_duration_since(*t) >= AWAY,
            Some(NewSound::Set { until, .. } | NewSound::Refused { until, .. }) => now >= *until,
            _ => false,
        };
        if over {
            self.end_new_sound(now);
        }
        if let Some(NewSound::Over { name, bad: false, since, left: None, .. }) = &self.new_sound {
            if now.saturating_duration_since(*since) >= HOLD {
                self.new_sound = Some(NewSound::Aim { name: sound::label(name), hot: None, left: None });
                self.open_for_sound();
            }
        }
    }

    /// When `tick_new_sound` next has something to do.
    pub(super) fn new_sound_wake(&self) -> Option<Instant> {
        let note = self.sound_note.as_ref().map(|(_, until)| *until);
        let sound = match &self.new_sound {
            Some(NewSound::Over { left: Some(t), .. } | NewSound::Aim { left: Some(t), .. }) => Some(*t + AWAY),
            Some(NewSound::Over { bad: false, since, .. }) => Some(*since + HOLD),
            Some(NewSound::Set { until, .. } | NewSound::Refused { until, .. }) => Some(*until),
            _ => None,
        };
        note.into_iter().chain(sound).min()
    }

    /// Sounds were added in the Settings window, for a moment or (an empty one) for later. A moment
    /// takes the first. One of them is played, and one note tells of them all.
    pub(super) fn add_sounds(&mut self, files: &[SoundFile], moment: &str, now: Instant) {
        if !self.live || (!moment.is_empty() && moment_name(moment).is_none()) {
            return;
        }
        let files = if moment.is_empty() { files } else { &files[..files.len().min(1)] };
        let dir = paths::sounds_dir(&self.home);
        let (mut kept, mut refused) = (vec![], vec![]);
        for file in files {
            match sound::add(&dir, Path::new(&file.path), file.seconds) {
                Ok((id, _)) => kept.push(id),
                Err(why) => refused.push(refusal(&file_name(&file.path), why)),
            }
        }
        let note = |text, bad, moment: &str| SoundNote { text, bad, moment: moment.to_string() };
        let note = match (kept.as_slice(), refused.first()) {
            ([], None) => return,
            ([], Some(why)) => note(why.clone(), true, ""),
            ([..], Some(why)) => {
                let why = why.strip_prefix("Not added. ").unwrap_or(why);
                note(format!("{} of {} added. {why}", kept.len(), files.len()), true, "")
            }
            ([id], None) => {
                let label = sound::label(id);
                let text = match moment_name(moment) {
                    Some(name) => format!("“{label}” now plays for {name}."),
                    None => format!("“{label}” added. Pick it for any moment below."),
                };
                note(text, false, moment)
            }
            ([..], None) => note(format!("{} sounds added. Pick them for any moment below.", kept.len()), false, ""),
        };
        if let Some(id) = kept.first() {
            self.use_sound(moment, id);
        }
        self.sound_note = Some((note, now + NOTE));
    }

    /// Removes the app's copy of one of the person's sounds. A moment that played it gets the
    /// sound it came with.
    pub(super) fn remove_sound(&mut self, id: &str, now: Instant) {
        if !self.live || !sound::remove(&paths::sounds_dir(&self.home), id) {
            return;
        }
        let first = Settings::default().sounds;
        let (mut used, mut back) = (false, "");
        for (moment, name) in self.settings.sounds.iter_mut().filter(|(_, name)| *name == id) {
            *name = first.get(moment).cloned().unwrap_or_else(|| "Off".to_string());
            used = true;
            // Some moments came with no sound.
            if name != "Off" {
                back = " The original sound is back.";
            } else if back.is_empty() {
                back = " That moment is off again.";
            }
        }
        if used {
            self.save_settings();
        }
        if matches!(&self.new_sound, Some(NewSound::Choose { id: shown, .. } | NewSound::Set { id: shown, .. }) if shown == id) {
            self.end_new_sound(now);
        }
        let text = format!("“{}” removed.{back}", sound::label(id));
        self.sound_note = Some((SoundNote { text, bad: false, moment: String::new() }, now + NOTE));
    }

    pub(super) fn new_sound_view(&self) -> Option<NewSoundView> {
        let line = |state, text: &String, bad| NewSoundView { state, text: text.clone(), bad, foot: String::new(), back: String::new(), sound: String::new(), moments: vec![] };
        let later = "You can change this any time in Settings.";
        let (state, text, foot, back, id, hot, on) = match self.new_sound.as_ref()? {
            NewSound::Over { text, bad, .. } => return Some(line("over", text, *bad)),
            NewSound::Refused { text, .. } => return Some(line("refused", text, true)),
            NewSound::Aim { name, hot, .. } => ("aim", format!("Drop “{name}” where it belongs"), later.to_string(), "", "", hot.as_deref(), None),
            NewSound::Choose { id, .. } => ("choose", format!("Play “{}” when…", sound::label(id)), later.to_string(), "Cancel", id.as_str(), None, None),
            NewSound::Set { id, moment, was, .. } => {
                let label = sound::label(id);
                let (text, foot) = match moment_name(moment) {
                    None => (format!("“{label}” is in your sounds"), "Find it any time in Settings, under Sounds.".to_string()),
                    Some(name) => match was.as_deref().filter(|w| *w != "Off" && *w != id) {
                        Some(was) => (format!("“{label}” it is"), format!("Replaces {} for {name}.", sound::shown(was))),
                        None => (format!("“{label}” it is"), format!("Now plays for {name}.")),
                    },
                };
                ("set", text, foot, "Undo", id.as_str(), None, Some(moment.as_str()))
            }
        };
        let later = MomentChoice {
            key: KEEP.to_string(),
            name: "Just keep it".to_string(),
            now: if on == Some(KEEP) { "Kept" } else { "Choose later" }.to_string(),
            hot: hot == Some(KEEP),
            on: on == Some(KEEP),
        };
        let moments = SOUND_MOMENTS
            .iter()
            .map(|(key, name, _)| MomentChoice {
                key: key.to_string(),
                name: name.to_string(),
                now: sound::shown(self.settings.sounds.get(*key).map(String::as_str).unwrap_or("Off")),
                hot: hot == Some(*key),
                on: on == Some(*key),
            })
            .chain([later])
            .collect();
        Some(NewSoundView { state, text, bad: false, foot, back: back.to_string(), sound: id.to_string(), moments })
    }

    /// A made-up sound at one of its stages, for a picture (PN13.2).
    pub(super) fn show_sound_picture(&mut self, stage: &str, now: Instant) {
        let id = "marimba.wav".to_string();
        let until = now + Duration::from_secs(3600);
        let over = |text: &str, bad| NewSound::Over { text: text.to_string(), bad, name: id.clone(), since: now, left: None };
        self.new_sound = Some(match stage {
            "over" => over("Drop to add “Marimba”", false),
            "bad" => over("That isn’t a sound file", true),
            "aim" => NewSound::Aim { name: "Marimba".to_string(), hot: Some("finished".to_string()), left: None },
            "set" => {
                let was = self.settings.sounds.insert("finished".to_string(), id.clone());
                NewSound::Set { id, new: true, moment: "finished".to_string(), was, until }
            }
            "kept" | "row" | "tab" => {
                // The Settings window with sounds of the person's own.
                self.made_up_sounds = vec!["doorbell.m4a".to_string(), id.clone()];
                self.settings.sounds.insert("finished".to_string(), id);
                return;
            }
            _ => NewSound::Choose { id, new: true },
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use super::*;
    use crate::model::Store;
    use serde_json::json;
    use std::path::PathBuf;

    fn home(tag: &str) -> PathBuf {
        let home = std::env::temp_dir().join(format!("code-alert-new-sound-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("Downloads")).unwrap();
        std::fs::write(home.join("Downloads/marimba.wav"), b"RIFF one").unwrap();
        std::fs::write(home.join("Downloads/invoice.pdf"), b"%PDF").unwrap();
        home
    }

    fn engine(tag: &str, now: Instant) -> Engine {
        let mut e = Engine::with(true, home(tag), Settings { onboarded: true, ..Default::default() }, Store::default(), None, now);
        e.last_hook_check = Some(now);
        e
    }

    fn act(e: &mut Engine, a: Act, now: Instant) -> Snapshot {
        e.update(Input { actions: vec![a], ..Default::default() }, now)
    }

    fn drag(place: &str, name: &str) -> Act {
        Act::DragSound { place: place.into(), name: name.into(), count: 1 }
    }

    fn let_go(e: &Engine, place: &str, name: &str, seconds: f32) -> Act {
        Act::DropSound { place: place.into(), path: e.home.join("Downloads").join(name).display().to_string(), count: 1, seconds }
    }

    fn add(path: &str, moment: &str) -> Act {
        Act::AddSounds { files: vec![SoundFile { path: path.into(), seconds: 1.0 }], moment: moment.into() }
    }

    fn kept(e: &Engine) -> Vec<String> {
        sound::custom_sounds(&paths::sounds_dir(&e.home))
    }

    fn state(s: &Snapshot) -> Option<&'static str> {
        s.new_sound.as_ref().map(|n| n.state)
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn a_sound_let_go_on_the_pill_asks_for_a_moment_and_is_set() {
        let t = Instant::now();
        let mut e = engine("pick", t);
        let s = act(&mut e, drag("pill", "marimba.wav"), t);
        assert_eq!((state(&s), s.open), (Some("over"), false));
        assert_eq!(s.new_sound.unwrap().text, "Drop to add “Marimba”");
        let a = let_go(&e, "pill", "marimba.wav", 1.0);
        let s = act(&mut e, a, t + ms(200));
        assert_eq!((state(&s), s.open), (Some("choose"), true));
        assert_eq!(e.settings.sounds["finished"], "Done", "nothing is set before a moment is picked");
        let s = act(&mut e, Act::GiveSound { moment: "finished".into() }, t + ms(900));
        let view = s.new_sound.unwrap();
        assert_eq!((view.state, view.foot.as_str(), view.back.as_str()), ("set", "Replaces Done for Finished.", "Undo"));
        assert!(view.moments.iter().any(|m| m.key == "finished" && m.on && m.now == "Marimba"));
        assert_eq!(s.sounds.len(), 1, "it plays once");
        assert_eq!(Settings::load(&paths::settings_path(&e.home)).sounds["finished"], "marimba.wav");
        // The original may go; the app has its own copy.
        std::fs::remove_file(e.home.join("Downloads/marimba.wav")).unwrap();
        assert!(sound::sound_file("marimba.wav", &paths::sounds_dir(&e.home)).is_some());
        let s = e.update(Input::default(), t + ms(900) + SET);
        assert_eq!((state(&s), s.open), (None, false), "the panel closes by itself");
    }

    #[test]
    fn a_sound_held_over_the_pill_opens_the_panel_and_can_be_let_go_on_a_moment() {
        let t = Instant::now();
        let mut e = engine("hold", t);
        let s = act(&mut e, drag("pill", "marimba.wav"), t);
        assert!(s.next_wake_ms.unwrap() <= 700);
        assert!(!act(&mut e, drag("pill", "marimba.wav"), t + ms(500)).open);
        let s = e.update(Input { pointer_in: true, ..Default::default() }, t + ms(700));
        assert_eq!((state(&s), s.open), (Some("aim"), true));
        // The window changed size under the pointer: gone for a moment is not gone.
        act(&mut e, drag("", ""), t + ms(800));
        let s = act(&mut e, drag("error", "marimba.wav"), t + ms(950));
        assert!(s.new_sound.unwrap().moments.iter().all(|m| m.hot == (m.key == "error")));
        let a = let_go(&e, "error", "marimba.wav", 1.0);
        let s = act(&mut e, a, t + ms(1200));
        assert_eq!(state(&s), Some("set"));
        assert_eq!(e.settings.sounds["error"], "marimba.wav");
    }

    #[test]
    fn a_file_dragged_away_leaves_nothing_behind() {
        let t = Instant::now();
        let mut e = engine("away", t);
        act(&mut e, drag("pill", "marimba.wav"), t);
        assert!(e.update(Input::default(), t + HOLD).open);
        act(&mut e, drag("", ""), t + ms(1000));
        let s = e.update(Input::default(), t + ms(1000) + AWAY);
        assert_eq!((state(&s), s.open), (None, false));
        assert!(kept(&e).is_empty());
    }

    #[test]
    fn hovering_does_not_open_the_panel_while_a_file_is_over_the_pill() {
        let t = Instant::now();
        let mut e = engine("hover", t);
        act(&mut e, drag("pill", "invoice.pdf"), t);
        for at in [100, 400, 2000] {
            let s = e.update(Input { pointer_in: true, ..Default::default() }, t + ms(at));
            assert_eq!((state(&s), s.open), (Some("over"), false));
        }
    }

    #[test]
    fn what_is_not_a_sound_is_refused_in_words_and_not_kept() {
        let t = Instant::now();
        let mut e = engine("refuse", t);
        let s = act(&mut e, drag("pill", "invoice.pdf"), t);
        assert!(s.new_sound.unwrap().bad);
        for (name, seconds, words) in [
            ("invoice.pdf", 1.0, "Not added. Try an MP3, M4A or WAV."),
            ("marimba.wav", 0.0, "“Marimba” won’t play. It may be damaged."),
            ("marimba.wav", 240.0, "“Marimba” is too long. Use one under 30 seconds."),
            ("gone.wav", 1.0, "“Gone” won’t play. It may be damaged."),
        ] {
            let a = let_go(&e, "finished", name, seconds);
            let s = act(&mut e, a, t);
            let view = s.new_sound.unwrap();
            assert_eq!((view.state, view.text.as_str()), ("refused", words));
        }
        let many = Act::DropSound { place: "pill".into(), path: e.home.join("Downloads/marimba.wav").display().to_string(), count: 2, seconds: 1.0 };
        assert_eq!(state(&act(&mut e, many, t)), Some("refused"));
        assert!(kept(&e).is_empty());
        assert_eq!(e.settings.sounds, Settings::default().sounds);
        assert_eq!(state(&e.update(Input::default(), t + REFUSED)), None);
    }

    #[test]
    fn cancel_undo_and_escape_put_everything_back() {
        let t = Instant::now();
        let mut e = engine("back", t);
        for (pick, back) in [(false, Act::SoundBack), (true, Act::SoundBack), (false, Act::Escape)] {
            let a = let_go(&e, "pill", "marimba.wav", 1.0);
            act(&mut e, a, t);
            assert_eq!(kept(&e), ["marimba.wav"]);
            if pick {
                act(&mut e, Act::GiveSound { moment: "finished".into() }, t);
            }
            let s = act(&mut e, back, t);
            assert_eq!((state(&s), s.open), (None, false));
            assert!(kept(&e).is_empty());
            assert_eq!(e.settings.sounds, Settings::default().sounds);
        }
        // A sound that was there before is not taken away by "Undo".
        let path = e.home.join("Downloads/marimba.wav").display().to_string();
        act(&mut e, add(&path, ""), t);
        let a = let_go(&e, "finished", "marimba.wav", 1.0);
        act(&mut e, a, t);
        act(&mut e, Act::SoundBack, t);
        assert_eq!(kept(&e), ["marimba.wav"]);
    }

    #[test]
    fn a_waiting_request_stays_first_and_the_panel_stays_open_for_it() {
        let t = Instant::now();
        let mut e = engine("asks", t);
        super::super::tests::approval(&mut e.store, "a", 1, "ls", t);
        e.store.sessions.push(crate::model::demo_store_calm(t).sessions.remove(0));
        let a = let_go(&e, "pill", "marimba.wav", 1.0);
        let s = act(&mut e, a, t);
        assert_eq!(s.sessions.len(), 1, "only what waits is shown above the moments");
        assert!(s.sessions[0].pending.is_some());
        // A request that arrives while a sound is chosen keeps the panel open afterwards.
        e.reveal(Opened::Attention, "claude:a", t);
        act(&mut e, Act::GiveSound { moment: "keep".into() }, t);
        let s = e.update(Input::default(), t + SET);
        assert_eq!((state(&s), s.open, s.sessions.len()), (None, true, 2));
        assert_eq!(kept(&e), ["marimba.wav"], "kept for later");
    }

    #[test]
    fn choosing_a_moment_does_not_count_as_having_seen_finished_work() {
        let t = Instant::now();
        let mut e = engine("unread", t);
        let mut s = crate::model::demo_store_calm(t).sessions.remove(0);
        s.phase = Phase::Done;
        s.unread = true;
        e.store.sessions.push(s);
        let a = let_go(&e, "finished", "marimba.wav", 1.0);
        e.update(Input { actions: vec![a], pointer_in: true, ..Default::default() }, t);
        assert!(!e.update(Input { pointer_in: true, ..Default::default() }, t + SET).open);
        assert!(e.store.sessions[0].unread);
    }

    #[test]
    fn settings_add_and_remove_sounds() {
        let t = Instant::now();
        let mut e = engine("settings", t);
        let path = e.home.join("Downloads/marimba.wav").display().to_string();
        let s = act(&mut e, add(&path, "error"), t);
        assert!(!s.open && s.new_sound.is_none(), "the panel has no part in it");
        assert_eq!(s.agents.custom_sounds, [("marimba.wav".to_string(), "Marimba".to_string())]);
        let note = s.agents.sound_note.unwrap();
        assert_eq!((note.text.as_str(), note.moment.as_str(), note.bad), ("“Marimba” now plays for Error.", "error", false));
        let s = act(&mut e, Act::RemoveSound { name: "marimba.wav".into() }, t);
        assert_eq!(s.agents.sound_note.unwrap().text, "“Marimba” removed. The original sound is back.");
        assert_eq!((e.settings.sounds["error"].as_str(), kept(&e).len()), ("Alarm chord", 0));
        assert!(e.update(Input::default(), t + NOTE).agents.sound_note.is_none());
        let path = e.home.join("Downloads/marimba.wav").display().to_string();
        act(&mut e, add(&path, "working"), t);
        let s = act(&mut e, Act::RemoveSound { name: "marimba.wav".into() }, t);
        assert_eq!(s.agents.sound_note.unwrap().text, "“Marimba” removed. That moment is off again.");
        // Only a sound in the folder can be removed.
        std::fs::write(e.home.join("keep.wav"), b"x").unwrap();
        act(&mut e, Act::RemoveSound { name: "../../keep.wav".into() }, t);
        assert!(e.home.join("keep.wav").exists());
    }

    #[test]
    fn nothing_is_taken_during_setup_or_in_a_picture() {
        let t = Instant::now();
        let mut e = engine("setup", t);
        e.setup = Some(0);
        let s = act(&mut e, drag("pill", "marimba.wav"), t);
        assert!(!s.takes_sounds && s.new_sound.is_none());
        e.setup = None;
        e.live = false;
        let a = let_go(&e, "finished", "marimba.wav", 1.0);
        let s = act(&mut e, a, t);
        assert!(!s.takes_sounds && s.new_sound.is_none());
        assert!(kept(&e).is_empty());
    }

    #[test]
    fn a_sound_another_moment_was_given_meanwhile_is_not_taken_away() {
        let t = Instant::now();
        let mut e = engine("shared", t);
        for pick in [None, Some("finished")] {
            let a = let_go(&e, "pill", "marimba.wav", 1.0);
            act(&mut e, a, t);
            if let Some(moment) = pick {
                act(&mut e, Act::GiveSound { moment: moment.into() }, t);
            }
            // Chosen in the Settings window, which lists it already.
            let mut settings = e.settings.clone();
            settings.sounds.insert("needs_you".into(), "marimba.wav".into());
            act(&mut e, Act::SetSettings { settings: Box::new(settings) }, t);
            act(&mut e, Act::SoundBack, t);
            assert_eq!((e.settings.sounds["needs_you"].as_str(), e.settings.sounds["finished"].as_str()), ("marimba.wav", "Done"));
            assert_eq!(kept(&e), ["marimba.wav"]);
            e.settings.sounds = Settings::default().sounds;
            sound::remove(&paths::sounds_dir(&e.home), "marimba.wav");
        }
    }

    #[test]
    fn another_file_passing_over_leaves_the_question_and_undo() {
        let t = Instant::now();
        let mut e = engine("passing", t);
        let a = let_go(&e, "pill", "marimba.wav", 1.0);
        act(&mut e, a, t);
        for (state_is, moment) in [("choose", None), ("set", Some("finished"))] {
            if let Some(moment) = moment {
                act(&mut e, Act::GiveSound { moment: moment.into() }, t);
            }
            act(&mut e, drag("pill", "invoice.pdf"), t);
            act(&mut e, drag("", ""), t);
            let a = let_go(&e, "error", "invoice.pdf", 1.0);
            act(&mut e, a, t);
            let s = e.update(Input::default(), t + AWAY * 2);
            assert_eq!((state(&s), s.open), (Some(state_is), true));
        }
    }

    #[test]
    fn a_request_arriving_under_the_moments_takes_no_click_for_a_second() {
        let t = Instant::now();
        let mut e = engine("slide", t);
        let a = let_go(&e, "pill", "marimba.wav", 1.0);
        act(&mut e, a, t);
        super::super::tests::approval(&mut e.store, "a", 1, "ls", t + ms(500));
        let req = ReqId { key: "claude:a".into(), sample: false, conn: 1 };
        for a in [Act::Deny { req: req.clone(), note: String::new() }, Act::PassThrough { req: req.clone() }] {
            let s = act(&mut e, a, t + ms(900));
            assert!(s.sessions[0].pending.is_some() && s.flash.is_some());
        }
        act(&mut e, Act::Deny { req, note: String::new() }, t + ms(1500));
        assert!(e.store.sessions[0].pending.is_none());
    }

    #[test]
    fn going_to_a_session_cancels_the_question() {
        let t = Instant::now();
        let mut e = engine("jump", t);
        e.store.sessions.push(crate::model::demo_store_calm(t).sessions.remove(0));
        let a = let_go(&e, "pill", "marimba.wav", 1.0);
        act(&mut e, a, t);
        // The going itself is not tried here: a session that is not there has nowhere to go.
        e.jump(&SesId { key: "claude:gone".into(), sample: false }, t);
        assert!(!e.open && kept(&e).is_empty());
    }

    #[test]
    fn work_that_finishes_behind_the_moments_stays_unread_and_is_shown_after() {
        let t = Instant::now();
        for by_hand in [true, false] {
            let mut e = engine("behind", t);
            act(&mut e, Act::Toggle, t);
            assert!(e.looked);
            if !by_hand {
                act(&mut e, Act::Toggle, t);
            }
            let a = let_go(&e, "pill", "marimba.wav", 1.0);
            act(&mut e, a, t);
            let mut s = crate::model::demo_store_calm(t).sessions.remove(0);
            (s.phase, s.unread) = (Phase::Done, true);
            e.store.sessions.push(s);
            if by_hand {
                assert!(!act(&mut e, Act::Toggle, t).open);
            } else {
                act(&mut e, Act::GiveSound { moment: "finished".into() }, t);
                e.reveal(Opened::Done, "claude:x", t);
                let s = e.update(Input::default(), t + SET);
                assert_eq!((state(&s), s.open, s.sessions.len()), (None, true, 1), "the finish gets its time");
                e.update(Input::default(), t + ms(6100));
                assert!(!e.update(Input::default(), t + ms(6600)).open);
            }
            assert!(e.store.sessions[0].unread);
        }
    }

    #[test]
    fn the_panel_does_not_come_back_under_the_pointer() {
        let t = Instant::now();
        let mut e = engine("hover-0", t);
        e.settings.hover_delay = 0.0;
        let a = let_go(&e, "finished", "marimba.wav", 1.0);
        act(&mut e, a, t);
        assert!(!e.update(Input { pointer_in: true, ..Default::default() }, t + SET).open);
    }

    #[test]
    fn several_sounds_at_once_get_one_note_and_play_one() {
        let t = Instant::now();
        let mut e = engine("several", t);
        std::fs::write(e.home.join("Downloads/bell.wav"), b"RIFF two").unwrap();
        let files = |names: &[&str]| names.iter().map(|n| SoundFile { path: e.home.join("Downloads").join(n).display().to_string(), seconds: 1.0 }).collect::<Vec<_>>();
        let (mixed, good) = (files(&["invoice.pdf", "marimba.wav", "bell.wav"]), files(&["marimba.wav", "bell.wav"]));
        let s = act(&mut e, Act::AddSounds { files: mixed, moment: "".into() }, t);
        let note = s.agents.sound_note.unwrap();
        assert_eq!((note.text.as_str(), note.bad, s.sounds.len()), ("2 of 3 added. Try an MP3, M4A or WAV.", true, 1));
        let s = act(&mut e, Act::AddSounds { files: good, moment: "".into() }, t);
        assert_eq!(s.agents.sound_note.unwrap().text, "2 sounds added. Pick them for any moment below.");
    }

    #[test]
    fn the_front_ends_words_are_understood() {
        let input: Input = serde_json::from_value(json!({"actions": [
            {"t": "drag_sound", "place": "pill", "name": "a.wav", "count": 1}, {"t": "drag_sound", "place": ""},
            {"t": "drop_sound", "place": "finished", "path": "/a.wav", "count": 1, "seconds": 1.5}, {"t": "give_sound", "moment": ""},
            {"t": "sound_back"}, {"t": "add_sounds", "files": [{"path": "/a.wav", "seconds": 1}], "moment": "error"}, {"t": "remove_sound", "name": "a.wav"}]}))
        .unwrap();
        assert_eq!(input.actions.len(), 7);
    }
}
