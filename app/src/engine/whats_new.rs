//! What is new (Panel PN16): after an update, each new feature worth showing is introduced once in
//! the open panel, one page each. Which pages there are, when they show and when they give way to a
//! request is decided here; the front end holds the words and draws the example.

use super::{Engine, Opened};
use crate::model::STEADY;
use serde::Serialize;
use std::collections::BTreeSet;
use std::time::Instant;

/// The features that have a page, newest first. A new one goes at the front, in the change that adds
/// the feature, with its words and its example in `WhatsNew.swift`. A name is never used again.
pub(super) const FEATURES: &[&str] = &["own_sounds", "working_sound"];
/// Pages shown at most, however many versions were skipped.
const PAGES: usize = 3;

/// The introduction, while it is in the open panel.
#[derive(Clone, Debug)]
pub(super) struct News {
    pages: Vec<&'static str>,
    at: usize,
    /// A request waits on a card, so nothing of this is shown.
    aside: bool,
    /// When it last took the place of a card.
    back: Option<Instant>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct NewsView {
    /// Which feature the page is about.
    pub feature: &'static str,
    /// The page's number, from 1, and how many there are.
    pub number: usize,
    pub count: usize,
}

/// The pages "Show" in About brings back.
pub(super) fn latest() -> Vec<&'static str> {
    FEATURES.iter().copied().take(PAGES).collect()
}

/// The settings' record of someone who was shown everything.
pub(super) fn seen() -> BTreeSet<String> {
    FEATURES.iter().map(|f| f.to_string()).collect()
}

impl Engine {
    fn start_news(&mut self, pages: Vec<&'static str>) {
        if !pages.is_empty() {
            self.news = Some(News { pages, at: 0, aside: self.any_waiting(), back: None });
        }
    }

    pub(super) fn any_waiting(&self) -> bool {
        self.store.sessions.iter().any(|s| s.pending.is_some())
    }

    /// At the start, for a person who was set up before: the features they were not shown yet.
    pub(super) fn greet_news(&mut self) {
        if self.setup_can_run() && !self.setup_running() {
            let new = FEATURES.iter().copied().filter(|f| !self.settings.news_seen.contains(*f));
            self.start_news(new.take(PAGES).collect());
        }
    }

    /// Nothing is new any more to whoever has seen the pages, or has only just set the app up.
    pub(super) fn all_seen(&mut self) {
        self.settings.news_seen.extend(seen());
    }

    /// The page that is shown now: none while a request waits or a dropped sound is given to a moment.
    pub(super) fn news_view(&self) -> Option<NewsView> {
        let news = self.news.as_ref().filter(|_| self.open && !self.any_waiting() && !self.choosing_moment())?;
        Some(NewsView { feature: news.pages[news.at], number: news.at + 1, count: news.pages.len() })
    }

    /// The page has only just taken a card's place: a click now was meant for the card.
    fn news_steadying(&self, now: Instant) -> bool {
        self.news.as_ref().and_then(|n| n.back).is_some_and(|t| now.saturating_duration_since(t) < STEADY)
    }

    /// On (`by` 1) or back (-1) a page; on from the last is the end.
    pub(super) fn turn_news(&mut self, by: isize, now: Instant) {
        if self.news_view().is_none() || self.news_steadying(now) {
            return;
        }
        let Some(news) = &mut self.news else { return };
        let to = news.at.saturating_add_signed(by);
        if to < news.pages.len() {
            news.at = to;
        } else {
            self.close();
        }
    }

    pub(super) fn skip_news(&mut self, now: Instant) {
        if self.news_view().is_some() && !self.news_steadying(now) {
            self.close();
        }
    }

    /// "Show in Settings": the window opens where the page's feature is set.
    pub(super) fn news_to_settings(&mut self, now: Instant) {
        if self.news_steadying(now) {
            return;
        }
        if let Some(page) = self.news_view() {
            self.show_settings = true;
            self.settings_place = Some(page.feature);
            self.refresh_statuses(now);
            self.close();
        }
    }

    /// "Show" in About: the latest pages, seen or not.
    pub(super) fn news_again(&mut self, now: Instant) {
        if !self.setup_can_run() || self.setup_running() || self.new_sound.is_some() {
            return;
        }
        self.start_news(latest());
        // A panel open for a request stays so; the pages come when it is answered.
        if !self.open {
            self.open_by_hand(false, now);
        } else if !self.any_waiting() {
            self.opened = Opened::Manual;
        }
    }

    /// Follows the requests that come and go, and ends with the panel: closed on a page, the pages
    /// have been seen; closed while a request waited, they come back at the next start.
    pub(super) fn watch_news(&mut self, now: Instant) {
        let waiting = self.any_waiting();
        let Some(news) = &mut self.news else { return };
        if news.aside && !waiting {
            news.back = Some(now);
        }
        news.aside = waiting;
        if self.setup_running() {
            self.news = None;
        } else if !self.open {
            self.news = None;
            if !waiting {
                self.all_seen();
                self.save_settings();
            }
        }
    }

    /// A picture of the page about `feature` (Panel PN13.1).
    pub(super) fn show_news_picture(&mut self, feature: &str, now: Instant) {
        if let Some(at) = latest().iter().position(|f| *f == feature) {
            self.start_news(latest());
            self.news.iter_mut().for_each(|n| n.at = at);
            self.force_open(true, now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use super::*;
    use crate::proto::Envelope;
    use serde_json::json;
    use std::path::Path;

    fn home(tag: &str) -> PathBuf {
        let home = std::env::temp_dir().join(format!("code-alert-news-{tag}-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        home
    }

    fn saved(home: &Path) -> Settings {
        Settings::load(&paths::settings_path(home))
    }

    fn start(home: &Path, now: Instant) -> Engine {
        let mut e = Engine::with(true, home.to_path_buf(), saved(home), Store::default(), None, now);
        e.greet(now);
        e
    }

    /// A person set up with a version from before any of this.
    fn updated(tag: &str, now: Instant) -> (PathBuf, Engine) {
        let home = home(tag);
        Settings { onboarded: true, ..Default::default() }.save(&paths::settings_path(&home));
        let e = start(&home, now);
        (home, e)
    }

    fn act(e: &mut Engine, a: Act, now: Instant) -> Snapshot {
        e.update(Input { actions: vec![a], ..Default::default() }, now)
    }

    fn look(e: &mut Engine, now: Instant) -> Snapshot {
        e.update(Input::default(), now)
    }

    fn page(s: &Snapshot) -> Option<(&'static str, usize, usize)> {
        s.news.as_ref().map(|n| (n.feature, n.number, n.count))
    }

    /// A request from an agent, as it arrives at the engine.
    fn ask(e: &mut Engine, now: Instant) -> ReqId {
        let payload = json!({"session_id": "s", "tool_name": "Bash", "tool_input": {"command": "ls"}, "cwd": "/tmp/x"});
        let env = Envelope { v: 1, source: "claude".into(), event: "PermissionRequest".into(), payload, ctx: Default::default(), wait: true };
        let effects = e.store.apply(&env, 7, &e.settings.clone(), now);
        e.handle_effects(effects, now);
        let s = e.store.sessions.iter().find(|s| s.pending.is_some()).expect("a request waits");
        ReqId { key: s.key.clone(), sample: false, conn: 7 }
    }

    fn answered(e: &mut Engine, now: Instant) {
        e.store.connection_closed(7, now);
        assert!(!e.any_waiting());
    }

    const S: Duration = Duration::from_secs(1);

    #[test]
    fn after_an_update_each_feature_has_a_page_and_done_ends_it_for_good() {
        let now = Instant::now();
        let (home, mut e) = updated("pages", now);
        let snap = look(&mut e, now);
        assert!(snap.open && snap.empty.is_none() && snap.sessions.is_empty());
        assert_eq!((page(&snap), snap.summary.as_str()), (Some(("own_sounds", 1, 2)), "What’s new"));
        assert_eq!(page(&act(&mut e, Act::NewsNext, now)), Some(("working_sound", 2, 2)));
        assert_eq!(page(&act(&mut e, Act::NewsBack, now)), Some(("own_sounds", 1, 2)));
        assert_eq!(page(&act(&mut e, Act::NewsBack, now)), Some(("own_sounds", 1, 2)), "nothing before the first");
        act(&mut e, Act::NewsNext, now);
        assert!(saved(&home).news_seen.is_empty(), "not over yet");
        let snap = act(&mut e, Act::NewsNext, now);
        assert!(snap.news.is_none() && !snap.open);
        let again = look(&mut start(&home, now), now);
        assert!(again.news.is_none() && again.open, "the next start only opens the panel as ever");
    }

    #[test]
    fn skipping_closing_and_going_to_settings_all_end_it_for_good() {
        let now = Instant::now();
        for (tag, a) in [("skip", Act::NewsSkip), ("escape", Act::Escape), ("toggle", Act::Toggle), ("settings", Act::NewsSettings)] {
            let (home, mut e) = updated(tag, now);
            look(&mut e, now);
            let snap = act(&mut e, a, now);
            assert!(snap.news.is_none() && !snap.open, "{tag}");
            assert_eq!((snap.show_settings, snap.settings_place), (tag == "settings", (tag == "settings").then_some("own_sounds")));
            assert_eq!(look(&mut e, now).settings_place, None, "said once");
            assert!(look(&mut start(&home, now), now).news.is_none(), "{tag}");
        }
    }

    #[test]
    fn only_what_was_not_shown_before_is_shown() {
        let now = Instant::now();
        let home = home("some");
        Settings { onboarded: true, news_seen: ["working_sound".to_string()].into(), ..Default::default() }.save(&paths::settings_path(&home));
        assert_eq!(page(&look(&mut start(&home, now), now)), Some(("own_sounds", 1, 1)));
    }

    #[test]
    fn a_new_person_is_set_up_and_never_told_what_is_new() {
        let now = Instant::now();
        let home = home("first");
        let mut e = start(&home, now);
        let snap = look(&mut e, now);
        assert!(snap.setup.is_some() && snap.news.is_none());
        act(&mut e, Act::SetupSkip, now);
        assert!(look(&mut start(&home, now), now).news.is_none());
    }

    #[test]
    fn it_stays_until_it_is_dealt_with_wherever_the_pointer_is() {
        let now = Instant::now();
        let (_, mut e) = updated("stays", now);
        for s in [0, 5, 60, 600] {
            assert!(look(&mut e, now + S * s).news.is_some(), "after {s}s");
        }
    }

    #[test]
    fn a_request_takes_its_place_at_once_and_it_comes_back_after() {
        let now = Instant::now();
        let (home, mut e) = updated("request", now);
        look(&mut e, now);
        act(&mut e, Act::NewsNext, now);
        ask(&mut e, now);
        let snap = look(&mut e, now);
        assert!(snap.news.is_none() && snap.open && snap.sessions[0].pending.is_some());
        assert_eq!(snap.summary, "1 waiting for you");
        // Nothing of it can be clicked meanwhile.
        for a in [Act::NewsNext, Act::NewsSkip, Act::NewsSettings] {
            let snap = act(&mut e, a, now);
            assert!(snap.open && !snap.show_settings);
        }
        let later = now + S * 30;
        assert!(look(&mut e, later).open);
        answered(&mut e, later);
        assert_eq!(page(&look(&mut e, later)), Some(("working_sound", 2, 2)), "on the page it was");
        // A second click meant for the card does nothing to the page.
        assert!(act(&mut e, Act::NewsNext, later + S / 2).news.is_some());
        assert!(act(&mut e, Act::NewsNext, later + S).news.is_none());
        assert!(!saved(&home).news_seen.is_empty());
    }

    #[test]
    fn a_click_meant_for_the_page_does_not_answer_the_request_that_took_its_place() {
        let now = Instant::now();
        let (_, mut e) = updated("click", now);
        look(&mut e, now);
        let req = ask(&mut e, now);
        look(&mut e, now);
        let snap = act(&mut e, Act::Deny { req: req.clone(), note: String::new() }, now + S / 2);
        assert!(snap.sessions[0].pending.is_some() && snap.flash.is_some());
        let snap = act(&mut e, Act::Deny { req, note: String::new() }, now + S);
        assert!(snap.sessions.iter().all(|s| s.pending.is_none()));
    }

    #[test]
    fn closed_while_a_request_waits_it_has_not_been_seen() {
        let now = Instant::now();
        let (home, mut e) = updated("unseen", now);
        look(&mut e, now);
        ask(&mut e, now);
        look(&mut e, now);
        assert!(!act(&mut e, Act::Toggle, now).open);
        answered(&mut e, now);
        assert!(act(&mut e, Act::Toggle, now).news.is_none(), "not in a panel opened for something else");
        assert!(look(&mut start(&home, now), now).news.is_some());
    }

    #[test]
    fn work_that_finishes_behind_it_is_still_marked_after() {
        let now = Instant::now();
        let (_, mut e) = updated("finished", now);
        look(&mut e, now);
        let env = |event: &str| Envelope { v: 1, source: "claude".into(), event: event.into(), payload: json!({"session_id": "s", "prompt": "go"}), ctx: Default::default(), wait: false };
        for event in ["UserPromptSubmit", "Stop"] {
            let effects = e.store.apply(&env(event), 0, &e.settings.clone(), now);
            e.handle_effects(effects, now);
        }
        let snap = e.update(Input { pointer_in: true, ..Default::default() }, now);
        assert!(snap.news.is_some() && snap.sessions.is_empty());
        act(&mut e, Act::NewsSkip, now);
        assert!(e.store.sessions[0].unread);
    }

    #[test]
    fn about_brings_it_back_and_setup_takes_its_place() {
        let now = Instant::now();
        let (_, mut e) = updated("again", now);
        look(&mut e, now);
        act(&mut e, Act::NewsSkip, now);
        let snap = act(&mut e, Act::NewsAgain, now);
        assert_eq!((page(&snap), snap.open), (Some(("own_sounds", 1, 2)), true));
        let snap = act(&mut e, Act::SetupAgain, now);
        assert!(snap.news.is_none() && snap.setup.is_some());
        assert!(act(&mut e, Act::NewsAgain, now).news.is_none(), "not during setup");
    }

    #[test]
    fn about_during_a_request_waits_for_the_answer() {
        let now = Instant::now();
        let (_, mut e) = updated("again-asks", now);
        act(&mut e, Act::NewsSkip, now);
        ask(&mut e, now);
        assert!(act(&mut e, Act::NewsAgain, now).news.is_none());
        answered(&mut e, now + S);
        assert!(look(&mut e, now + S).news.is_some());
    }

    #[test]
    fn a_sound_dropped_on_the_page_is_given_to_a_moment_and_the_page_comes_back() {
        let now = Instant::now();
        let (_, mut e) = updated("drop", now);
        assert!(look(&mut e, now).takes_sounds);
        let snap = act(&mut e, Act::DragSound { place: "pill".into(), name: "a.wav".into(), count: 1 }, now);
        assert!(snap.news.is_none() && snap.new_sound.is_some());
        act(&mut e, Act::DragSound { place: String::new(), name: String::new(), count: 0 }, now);
        assert!(look(&mut e, now + S).news.is_some());
    }

    #[test]
    fn the_window_cannot_change_what_was_seen() {
        let now = Instant::now();
        let (home, mut e) = updated("window", now);
        act(&mut e, Act::NewsSkip, now);
        let sent = Settings { onboarded: true, volume: 0.1, ..Default::default() };
        act(&mut e, Act::SetSettings { settings: Box::new(sent) }, now);
        assert_eq!((saved(&home).news_seen.len(), saved(&home).volume), (FEATURES.len(), 0.1));
    }

    #[test]
    fn pictures_and_recordings_have_none_but_the_demo_of_it() {
        let now = Instant::now();
        let settings = Settings { onboarded: true, ..Default::default() };
        let mut recording = Engine::with(true, home("recording"), settings.clone(), Store::default(), None, now);
        assert!(act(&mut recording, Act::NewsAgain, now).news.is_none());
        let mut demo = Engine::with(false, PathBuf::new(), settings, Store::default(), None, now);
        demo.show_news_picture("working_sound", now);
        assert_eq!(page(&look(&mut demo, now)), Some(("working_sound", 2, 2)));
    }
}
