//! The sound for agents at work: once as each starts, or over and over until the last is done
//! (Settings ST4.7).

use super::{Engine, PlaySound};
use crate::paths;
use crate::sound;
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Instant;

#[derive(Default)]
pub(super) struct AtWork {
    /// The sessions in the middle of a turn, so that one that waited for the person and goes on
    /// does not count as starting again.
    sessions: HashSet<String>,
    /// The sound being repeated, by the name it was chosen by. Looked up once, not every snapshot.
    looped: Option<(String, PathBuf)>,
}

impl AtWork {
    pub(super) fn looping(&self) -> bool {
        self.looped.is_some()
    }
}

impl Engine {
    /// Asks for the sound as an agent starts, and says what to repeat for now, if anything. The
    /// front end lets a sound it has begun play to its end.
    pub(super) fn working_sound(&mut self, now: Instant) -> Option<PlaySound> {
        // Samples and the tour are made up: nobody is at work.
        let real = || self.store.sessions.iter().filter(|s| !s.sample);
        let at_work: HashSet<String> =
            real().filter(|s| s.phase.working() || (s.phase.needs_person() && self.at_work.sessions.contains(&s.key))).map(|s| s.key.clone()).collect();
        let started = at_work.iter().any(|key| !self.at_work.sessions.contains(key));
        // One that has gone quiet for too long may never say that it is done.
        let busy = real().any(|s| s.phase.working() && self.stalled(s, now).is_none());
        self.at_work.sessions = at_work;
        if !self.settings.working_loop {
            self.at_work.looped = None;
            if started {
                self.sound("working");
            }
            return None;
        }
        let name = self.settings.sounds.get("working").cloned().unwrap_or_default();
        if !busy || self.sounds.silent(&self.settings) {
            self.at_work.looped = None;
            return None;
        }
        let begins = self.at_work.looped.is_none();
        if self.at_work.looped.as_ref().is_none_or(|(n, _)| *n != name) {
            self.at_work.looped = sound::sound_file(&name, &paths::sounds_dir(&self.home)).map(|file| (name, file));
        }
        let path = self.at_work.looped.as_ref()?.1.display().to_string();
        if begins {
            // Just chosen, with an agent at work: the loop is what lets it be heard.
            self.play.retain(|p| p.path != path);
        }
        Some(PlaySound { path, volume: self.settings.volume.clamp(0.0, 1.0) })
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::model::Store;
    use crate::proto::Envelope;
    use serde_json::json;

    fn engine(tag: &str, looped: bool, now: Instant) -> Engine {
        let home = std::env::temp_dir().join(format!("code-alert-working-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        let mut settings = Settings { onboarded: true, working_loop: looped, ..Default::default() };
        settings.sounds.values_mut().for_each(|s| *s = "Off".into());
        settings.sounds.insert("working".into(), "Wave".into());
        let mut e = Engine::with(true, home, settings, Store::default(), None, now);
        e.last_hook_check = Some(now);
        e
    }

    fn tell(e: &mut Engine, session: &str, event: &str, now: Instant) {
        let payload = json!({"session_id": session, "cwd": "/nowhere", "prompt": "go", "tool_name": "Bash", "tool_input": {"command": "ls"}});
        let env = Envelope { v: 1, source: "claude".into(), event: event.into(), payload, ctx: Default::default(), wait: false };
        e.store.apply(&env, 0, &Settings::default(), now);
    }

    /// Sounds played once, and whether one is repeated. The wait is for the guard on the same
    /// moment coming twice (ST4.2), which goes by the real clock.
    fn heard(e: &mut Engine, now: Instant) -> (usize, bool) {
        e.sounds = Sounds::new(e.live);
        let s = e.update(Input::default(), now);
        (s.sounds.len(), s.loop_sound.is_some())
    }

    #[test]
    fn it_is_off_and_does_not_loop_until_the_person_says_so() {
        let s = Settings::default();
        assert_eq!((s.sounds["working"].as_str(), s.working_loop), ("Off", false));
        let t = Instant::now();
        for looped in [false, true] {
            let mut e = engine("off", looped, t);
            e.settings.sounds.remove("working");
            tell(&mut e, "a", "UserPromptSubmit", t);
            assert_eq!(heard(&mut e, t), (0, false), "a file from before the moment is as Off");
        }
    }

    #[test]
    fn it_plays_once_as_each_agent_starts() {
        let t = Instant::now();
        let mut e = engine("once", false, t);
        assert_eq!(heard(&mut e, t), (0, false));
        tell(&mut e, "a", "UserPromptSubmit", t);
        assert_eq!(heard(&mut e, t), (1, false));
        tell(&mut e, "a", "PreToolUse", t);
        assert_eq!(heard(&mut e, t), (0, false), "still the same turn");
        tell(&mut e, "b", "UserPromptSubmit", t);
        assert_eq!(heard(&mut e, t), (1, false), "another agent starts");
        tell(&mut e, "a", "Stop", t);
        assert_eq!(heard(&mut e, t), (0, false));
        tell(&mut e, "a", "UserPromptSubmit", t);
        assert_eq!(heard(&mut e, t), (1, false), "its next turn");
    }

    #[test]
    fn going_on_after_a_request_is_not_starting() {
        let t = Instant::now();
        let mut e = engine("request", false, t);
        tell(&mut e, "a", "UserPromptSubmit", t);
        assert_eq!(heard(&mut e, t), (1, false));
        super::super::tests::approval(&mut e.store, "a", 1, "ls", t);
        assert_eq!(heard(&mut e, t), (0, false));
        let req = ReqId { key: "claude:a".into(), sample: false, conn: 1 };
        e.act(Act::Deny { req, note: String::new() }, t);
        assert!(e.store.sessions[0].phase.working());
        assert_eq!(heard(&mut e, t), (0, false));
    }

    #[test]
    fn the_loop_lasts_until_the_last_agent_is_done() {
        let t = Instant::now();
        let mut e = engine("loop", true, t);
        assert_eq!(heard(&mut e, t), (0, false));
        tell(&mut e, "a", "UserPromptSubmit", t);
        tell(&mut e, "b", "UserPromptSubmit", t);
        assert_eq!(heard(&mut e, t), (0, true));
        // One waits for the person, the other works on.
        super::super::tests::approval(&mut e.store, "a", 1, "ls", t);
        assert_eq!(heard(&mut e, t), (0, true));
        tell(&mut e, "b", "Stop", t);
        assert_eq!(heard(&mut e, t), (0, false), "only one that waits is left");
        let req = ReqId { key: "claude:a".into(), sample: false, conn: 1 };
        e.act(Act::Deny { req, note: String::new() }, t);
        assert_eq!(heard(&mut e, t), (0, true));
        tell(&mut e, "a", "Stop", t);
        assert_eq!(heard(&mut e, t), (0, false));
    }

    #[test]
    fn the_loop_stops_for_silence_for_a_stall_and_for_made_up_sessions() {
        let t = Instant::now();
        let mut e = engine("silence", true, t);
        tell(&mut e, "a", "UserPromptSubmit", t);
        assert_eq!(heard(&mut e, t), (0, true));
        e.act(Act::ToggleSounds, t);
        assert_eq!(heard(&mut e, t), (0, false));
        e.act(Act::ToggleSounds, t);
        assert_eq!(heard(&mut e, t), (0, true));
        e.settings.stall_minutes = 1;
        assert_eq!(heard(&mut e, t + Duration::from_secs(120)), (0, false));
        let mut e = engine("samples", true, t);
        e.store.show_samples(demo_store_calm(t));
        assert_eq!(heard(&mut e, t), (0, false));
        let mut e = engine("picture", true, t);
        e.live = false;
        tell(&mut e, "a", "UserPromptSubmit", t);
        assert_eq!(heard(&mut e, t), (0, false));
    }

    #[test]
    fn the_engine_wakes_to_end_a_loop_by_itself() {
        let t = Instant::now();
        let mut e = engine("wake", true, t);
        tell(&mut e, "a", "UserPromptSubmit", t);
        assert!(e.update(Input::default(), t).next_wake_ms.unwrap() <= 30_000);
    }

    #[test]
    fn choosing_the_sound_while_an_agent_works_is_heard_once() {
        let t = Instant::now();
        let mut e = engine("choose", true, t);
        e.settings.sounds.insert("working".into(), "Off".into());
        tell(&mut e, "a", "UserPromptSubmit", t);
        assert_eq!(heard(&mut e, t), (0, false));
        for (name, once) in [("Wave", 0), ("Done", 1)] {
            let mut settings = e.settings.clone();
            settings.sounds.insert("working".into(), name.into());
            e.act(Act::SetSettings { settings: Box::new(settings) }, t);
            e.act(Act::TestSound { name: name.into() }, t);
            // The second is tried at once, as the first has yet to play to its end.
            assert_eq!(heard(&mut e, t), (once, true), "{name}");
        }
    }

    #[test]
    fn the_snapshot_calls_it_loop() {
        let t = Instant::now();
        let mut e = engine("json", true, t);
        tell(&mut e, "a", "UserPromptSubmit", t);
        let json = serde_json::to_value(e.update(Input::default(), t)).unwrap();
        assert!(json["loop"]["path"].as_str().unwrap().ends_with("wave.wav"));
    }
}
