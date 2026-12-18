//! Chooses the sound for a moment: one of Code Alert's own or one of the Mac's, as the person set.
//! The app plays it.

use crate::settings::{Settings, OWN_SOUNDS};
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

/// Where the player can find a sound. Code Alert's own are part of the program, so they are put in
/// the person's temporary folder first.
pub fn sound_file(name: &str) -> Option<std::path::PathBuf> {
    if name.is_empty() || name == "Off" || name.contains('/') || name.contains("..") {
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
    let p = std::path::Path::new("/System/Library/Sounds").join(format!("{name}.aiff"));
    p.is_file().then_some(p)
}

impl Sounds {
    pub fn new(live: bool) -> Self {
        Self { last: None, live }
    }

    /// The sound to play for `moment` and how loud, or nothing when sounds are off, it is quiet
    /// hours, or the same moment just played.
    pub fn pick(&mut self, moment: &str, settings: &Settings) -> Option<(std::path::PathBuf, f32)> {
        if !self.live || !settings.sounds_on || settings.is_quiet(minute_of_day()) {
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
        let file = sound_file(settings.sounds.get(moment)?)?;
        Some((file, settings.volume.clamp(0.0, 1.0)))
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
            assert_eq!(std::fs::read(sound_file(name).unwrap()).unwrap(), *sound);
            assert_eq!(&sound[..4], b"RIFF");
        }
        assert!(sound_file("Off").is_none());
        assert!(sound_file("../done").is_none());
    }
}
