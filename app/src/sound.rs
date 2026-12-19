//! Chooses the sound for a moment: one of Code Alert's own, one of the Mac's or one the person added,
//! as they set. Keeps the sounds they add. The app plays it.

use crate::settings::{Settings, OWN_SOUNDS};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub struct Sounds {
    last: Option<(String, Instant)>,
    /// When false nothing is ever played (used for the preview picture).
    pub live: bool,
}

pub(crate) fn minute_of_day() -> u32 {
    // Local time without pulling in a date library.
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        (tm.tm_hour * 60 + tm.tm_min) as u32
    }
}

const CUSTOM_EXTENSIONS: &[&str] = &[".wav", ".aif", ".aiff", ".caf", ".m4a", ".mp3"];

fn name_safe(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\\']) && !name.contains("..") && !name.chars().any(char::is_control)
}

fn custom_name_ok(name: &str) -> bool {
    if !name_safe(name) || name.starts_with('.') {
        return false;
    }
    let lower = name.to_lowercase();
    CUSTOM_EXTENSIONS.iter().any(|e| lower.ends_with(e))
}

/// A file that can be added goes by one of the names sound files have.
pub fn is_sound_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    CUSTOM_EXTENSIONS.iter().any(|e| lower.ends_with(e) && lower.len() > e.len())
}

/// What one of the person's sounds is called on screen: its file's name without the ending, so
/// `front-door.wav` reads `Front door`.
pub fn label(name: &str) -> String {
    let stem = if is_sound_name(name) { name.rsplit_once('.').map_or(name, |(s, _)| s) } else { name };
    let words = stem.split(|c: char| c == '-' || c == '_' || c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let mut chars = words.chars();
    let text: String = match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => "Sound".to_string(),
    };
    if text.chars().count() > LABEL { text.chars().take(LABEL - 1).chain(['…']).collect() } else { text }
}

/// Any sound's name as it is shown: the person's own without their endings, the others as they are.
pub fn shown(name: &str) -> String {
    if custom_name_ok(name) { label(name) } else { name.to_string() }
}

/// The longest label, in characters.
const LABEL: usize = 24;
/// The longest sound that can be added, in seconds: nothing stops one that is playing.
pub const LONGEST: u32 = 30;
/// The largest file that can be added: 30 seconds of the plainest recording fit several times.
const LARGEST: u64 = 25 * 1024 * 1024;

/// Why a file was not added.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NotSound,
    WontPlay,
    TooLong,
    NotSaved,
}

/// Copies a file into the person's sounds. `seconds` is how long the player says it plays, 0 when
/// it cannot play it. Gives back the name it is kept under and whether the copy is new: a file
/// that is there already, under the same name with the same bytes, is used as it is.
pub fn add(dir: &Path, from: &Path, seconds: f32) -> Result<(String, bool), Refusal> {
    let name = from.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if !is_sound_name(&name) {
        return Err(Refusal::NotSound);
    }
    // Looked at before it is opened: opening a pipe would wait for ever.
    let there = std::fs::metadata(from).map_err(|_| Refusal::WontPlay)?;
    if !there.is_file() || there.len() == 0 || !seconds.is_finite() || seconds <= 0.0 {
        return Err(Refusal::WontPlay);
    }
    if seconds > LONGEST as f32 || there.len() > LARGEST {
        return Err(Refusal::TooLong);
    }
    let bytes = std::fs::read(from).map_err(|_| Refusal::WontPlay)?;
    let (stem, ending) = name.rsplit_once('.').ok_or(Refusal::NotSound)?;
    let stem: String = stem.chars().filter(|c| !c.is_control() && !matches!(c, '/' | '\\' | ':')).take(60).collect();
    let stem = stem.replace("..", "");
    let stem = stem.trim_matches(|c: char| c == '.' || c.is_whitespace());
    let stem = if stem.is_empty() { "sound" } else { stem };
    let ending = ending.to_lowercase();
    std::fs::create_dir_all(dir).map_err(|_| Refusal::NotSaved)?;
    for n in 1..1000 {
        let name = if n == 1 { format!("{stem}.{ending}") } else { format!("{stem} {n}.{ending}") };
        let to = dir.join(&name);
        // Never over a file, or through a link, that is there.
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&to) {
            Ok(mut file) => {
                use std::io::Write;
                if file.write_all(&bytes).is_err() {
                    let _ = std::fs::remove_file(&to);
                    return Err(Refusal::NotSaved);
                }
                return Ok((name, true));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let listed = custom_sounds(dir).contains(&name);
                if listed && std::fs::read(&to).is_ok_and(|b| b == bytes) {
                    return Ok((name, false));
                }
            }
            Err(_) => return Err(Refusal::NotSaved),
        }
    }
    Err(Refusal::NotSaved)
}

/// Deletes the app's copy of one of the person's sounds. Says whether it was there.
pub fn remove(dir: &Path, name: &str) -> bool {
    custom_sounds(dir).iter().any(|n| n == name) && std::fs::remove_file(dir.join(name)).is_ok()
}

/// The sounds the person added, by the names of their files.
pub fn custom_sounds(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| custom_name_ok(n))
        .collect();
    names.sort();
    names
}

/// Where the player can find a sound. Code Alert's own are part of the program, so they are put in
/// the person's temporary folder first.
pub fn sound_file(name: &str, dir: &Path) -> Option<PathBuf> {
    if name == "Off" || !name_safe(name) {
        return None;
    }
    if let Some((_, file, sound, _)) = OWN_SOUNDS.iter().find(|(n, ..)| *n == name) {
        let dir = std::env::temp_dir().join("code-alert-sounds");
        let p = dir.join(file);
        if std::fs::read(&p).map(|there| there != *sound).unwrap_or(true) {
            std::fs::create_dir_all(&dir).ok()?;
            std::fs::write(&p, sound).ok()?;
        }
        return Some(p);
    }
    let p = Path::new("/System/Library/Sounds").join(format!("{name}.aiff"));
    if p.is_file() {
        return Some(p);
    }
    // Looked up by listing: the Mac's file system matches names without regard to case, so a
    // stored name that the listing does not hold would still open a file.
    custom_sounds(dir).iter().any(|n| n == name).then(|| dir.join(name))
}

impl Sounds {
    pub fn new(live: bool) -> Self {
        Self { last: None, live }
    }

    /// Nothing is played now, whatever is chosen.
    pub fn silent(&self, settings: &Settings) -> bool {
        !self.live || !settings.sounds_on || settings.is_quiet(minute_of_day())
    }

    fn file(&self, moment: &str, settings: &Settings, dir: &Path) -> Option<(PathBuf, f32)> {
        if self.silent(settings) {
            return None;
        }
        let file = sound_file(settings.sounds.get(moment)?, dir)?;
        Some((file, settings.volume.clamp(0.0, 1.0)))
    }

    /// The sound to play for `moment` and how loud, or nothing when sounds are off, it is quiet
    /// hours, or the same moment just played.
    pub fn pick(&mut self, moment: &str, settings: &Settings, dir: &Path) -> Option<(PathBuf, f32)> {
        if self.silent(settings) {
            return None;
        }
        // The same moment twice within a second is one sound.
        let now = Instant::now();
        if let Some((m, at)) = &self.last {
            if m == moment && now.duration_since(*at) < Duration::from_millis(900) {
                return None;
            }
        }
        self.last = Some((moment.to_string(), now));
        self.file(moment, settings, dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{SOUND_MOMENTS, SYSTEM_SOUNDS};

    #[test]
    fn every_moment_has_a_default_sound_that_is_there() {
        let s = Settings::default();
        assert_eq!(s.sounds.len(), SOUND_MOMENTS.len());
        for (moment, ..) in SOUND_MOMENTS {
            let name = s.sounds[*moment].as_str();
            assert!(name == "Off" || OWN_SOUNDS.iter().any(|(n, ..)| *n == name) || SYSTEM_SOUNDS.contains(&name), "{moment}: {name}");
        }
        for (name, _, sound, _) in OWN_SOUNDS {
            assert!(!SYSTEM_SOUNDS.contains(name));
            assert_eq!(std::fs::read(sound_file(name, std::path::Path::new("/nonexistent")).unwrap()).unwrap(), *sound);
            assert_eq!(&sound[..4], b"RIFF");
        }
        assert!(sound_file("Off", std::path::Path::new("/nonexistent")).is_none());
        assert!(sound_file("../done", std::path::Path::new("/nonexistent")).is_none());
    }

    use std::path::PathBuf;

    fn fresh(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("code-alert-custom-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn custom_files_are_listed_by_whole_name() {
        let d = fresh("list");
        std::fs::write(d.join("a.wav"), b"x").unwrap();
        std::fs::write(d.join("B.MP3"), b"x").unwrap();
        assert_eq!(custom_sounds(&d), vec!["B.MP3".to_string(), "a.wav".to_string()]);
        assert_eq!(sound_file("a.wav", &d), Some(d.join("a.wav")));
        assert_eq!(sound_file("B.MP3", &d), Some(d.join("B.MP3")));
    }

    #[test]
    fn custom_unfit_entries_are_not_listed() {
        let d = fresh("unfit");
        std::fs::write(d.join("n.txt"), b"x").unwrap();
        std::fs::write(d.join(".h.wav"), b"x").unwrap();
        std::fs::create_dir_all(d.join("x.wav")).unwrap();
        std::fs::create_dir_all(d.join("sub")).unwrap();
        std::fs::write(d.join("sub/in.wav"), b"x").unwrap();
        assert!(custom_sounds(&d).is_empty());
        for n in ["n.txt", ".h.wav", "x.wav", "in.wav", "sub/in.wav"] {
            assert!(sound_file(n, &d).is_none(), "{n}");
        }
    }

    #[test]
    fn custom_missing_folder_gives_nothing() {
        let d = std::env::temp_dir().join(format!("code-alert-custom-missing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert!(custom_sounds(&d).is_empty());
        assert!(sound_file("a.wav", &d).is_none());
    }

    #[test]
    fn custom_bad_names_give_nothing() {
        let d = fresh("bad");
        std::fs::create_dir_all(d.join("a")).unwrap();
        std::fs::write(d.join("a/b.wav"), b"x").unwrap();
        std::fs::write(d.join("..wav"), b"x").unwrap();
        std::fs::write(d.join("x\\y.wav"), b"x").unwrap();
        std::fs::write(d.join("l\n.wav"), b"x").unwrap();
        for n in ["a/b.wav", "..wav", "x\\y.wav", "l\n.wav", "", "Off"] {
            assert!(sound_file(n, &d).is_none(), "{n:?}");
        }
        assert!(custom_sounds(&d).is_empty());
    }

    #[test]
    fn custom_folder_does_not_shadow_other_sounds() {
        let d = fresh("shadow");
        std::fs::write(d.join("Done"), b"x").unwrap();
        std::fs::write(d.join("Ping"), b"x").unwrap();
        let own = sound_file("Done", &d).unwrap();
        assert_eq!(std::fs::read(own).unwrap(), OWN_SOUNDS.iter().find(|(n, ..)| *n == "Done").unwrap().2);
        if let Some(p) = sound_file("Ping", &d) {
            assert_eq!(p, std::path::Path::new("/System/Library/Sounds/Ping.aiff"));
        }
    }

    #[test]
    fn custom_removed_file_gives_nothing() {
        let d = fresh("gone");
        std::fs::write(d.join("a.wav"), b"x").unwrap();
        assert_eq!(custom_sounds(&d).len(), 1);
        std::fs::remove_file(d.join("a.wav")).unwrap();
        assert!(sound_file("a.wav", &d).is_none());
    }

    #[test]
    fn custom_name_differing_only_in_case_gives_nothing() {
        let d = fresh("case");
        std::fs::write(d.join("a.wav"), b"x").unwrap();
        assert!(sound_file("a.wav", &d).is_some());
        assert!(sound_file("A.WAV", &d).is_none());
    }

    #[test]
    fn labels_read_like_names() {
        for (file, words) in [("marimba.wav", "Marimba"), ("front-door_bell.MP3", "Front door bell"), ("my.song.m4a", "My.song"), ("-.wav", "Sound")] {
            assert_eq!(label(file), words);
        }
        assert_eq!(label(&format!("{}.wav", "a".repeat(80))).chars().count(), LABEL);
        assert_eq!((shown("Knock knock"), shown("marimba.wav")), ("Knock knock".to_string(), "Marimba".to_string()));
    }

    #[test]
    fn adding_never_writes_over_a_sound_and_always_lists_what_it_kept() {
        let d = fresh("add");
        let (from, to) = (d.join("from"), d.join("to"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::write(from.join("a.WAV"), b"one").unwrap();
        assert_eq!(add(&to, &from.join("a.WAV"), 1.0), Ok(("a.wav".into(), true)));
        assert_eq!(add(&to, &from.join("a.WAV"), 1.0), Ok(("a.wav".into(), false)));
        std::fs::write(from.join("a.WAV"), b"two").unwrap();
        assert_eq!(add(&to, &from.join("a.WAV"), 1.0), Ok(("a 2.wav".into(), true)));
        assert_eq!(std::fs::read(to.join("a.wav")).unwrap(), b"one");
        // A link in the folder is neither followed nor written through.
        std::os::unix::fs::symlink(d.join("outside"), to.join("b.wav")).unwrap();
        std::fs::write(from.join("b.wav"), b"b").unwrap();
        assert_eq!(add(&to, &from.join("b.wav"), 1.0), Ok(("b 2.wav".into(), true)));
        assert!(!d.join("outside").exists());
        for odd in ["..hidden.wav", "x..y.wav", "tab\there.wav", "back\\slash.wav", "...wav"] {
            std::fs::write(from.join(odd), odd.as_bytes()).unwrap();
            let (name, _) = add(&to, &from.join(odd), 1.0).unwrap();
            assert!(custom_sounds(&to).contains(&name), "{odd:?} was kept as {name:?}");
        }
        assert!(remove(&to, "a.wav") && !remove(&to, "a.wav") && !remove(&to, "b.wav"));
    }

    #[test]
    fn custom_symlinks_are_not_sounds() {
        let d = fresh("link");
        std::os::unix::fs::symlink("/etc/hosts", d.join("link.wav")).unwrap();
        assert!(custom_sounds(&d).is_empty());
        assert!(sound_file("link.wav", &d).is_none());
    }
}
