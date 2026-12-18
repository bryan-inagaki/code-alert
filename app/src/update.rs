//! Whether a newer Code Alert has been released. The app asks GitHub for the name of the latest
//! release and hands it over; what it means is decided here. Nothing in that answer is trusted
//! beyond a version number: the page to open is fixed, never taken from the answer.

/// Where the app asks. It sends nothing but the request itself.
pub const LATEST: &str = "https://api.github.com/repos/bryan-inagaki/code-alert/releases/latest";
/// Where a person is sent to get the new version.
pub const PAGE: &str = "https://github.com/bryan-inagaki/code-alert/releases/latest";
/// The feed the updater reads when the person clicks Install, and no other (Settings ST8.10).
pub const FEED: &str = "https://github.com/bryan-inagaki/code-alert/releases/latest/download/appcast.xml";
/// Where every archive the updater may fetch lives (Settings ST8.11).
pub const ARCHIVES: &str = "https://github.com/bryan-inagaki/code-alert/releases/download/";
/// The longest archive address the updater may fetch.
const ARCHIVE_MAX: usize = 300;

/// Whether the updater may fetch the archive at `url`: under this project's releases, at most 300
/// characters, with nothing in it that could lead elsewhere (no `@`, `..`, `%`, `\`, space or
/// control character) (Settings ST8.11).
pub fn archive_ok(url: &str) -> bool {
    url.chars().count() <= ARCHIVE_MAX
        && url.len() > ARCHIVES.len()
        && url.starts_with(ARCHIVES)
        && !url.contains("..")
        && !url.chars().any(|c| matches!(c, '@' | '%' | '\\') || c.is_whitespace() || c.is_control())
}

/// The numbers of a version such as "0.1.2" or "v0.1.2": two to four of them, nothing else.
fn numbers(text: &str) -> Option<Vec<u32>> {
    let text = text.strip_prefix('v').unwrap_or(text);
    let parts: Vec<&str> = text.split('.').collect();
    if !(2..=4).contains(&parts.len()) {
        return None;
    }
    parts.iter().map(|p| if !p.is_empty() && p.len() <= 6 && p.bytes().all(|b| b.is_ascii_digit()) { p.parse().ok() } else { None }).collect()
}

/// The version a release tag names, written plainly, when it is newer than `current`. A tag that
/// is not a plain version (a test release, anything unexpected) is no news.
pub fn newer(tag: &str, current: &str) -> Option<String> {
    let (new, mut old) = (numbers(tag)?, numbers(current)?);
    let mut padded = new.clone();
    let width = padded.len().max(old.len());
    padded.resize(width, 0);
    old.resize(width, 0);
    (padded > old).then(|| new.iter().map(u32::to_string).collect::<Vec<_>>().join("."))
}

/// Whether `version` is past `skipped`, the version whose notice was put off with "Later": newer
/// than it, or any version at all when `skipped` is empty or not a version (Settings ST8.5).
pub fn past(version: &str, skipped: &str) -> bool {
    numbers(skipped).is_none() || newer(version, skipped).is_some()
}

/// A version newer than `current`, for a picture of the notice (Settings ST8.8): the next minor one.
pub fn made_up_newer(current: &str) -> String {
    match numbers(current).as_deref() {
        Some([major, minor, ..]) => format!("{major}.{}.0", minor.saturating_add(1)),
        _ => "99.0.0".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_later_version_is_news_and_nothing_else_is() {
        assert_eq!(newer("v0.1.2", "0.1.1").as_deref(), Some("0.1.2"));
        assert_eq!(newer("0.2.0", "0.1.9").as_deref(), Some("0.2.0"));
        assert_eq!(newer("v1.0", "0.9.9").as_deref(), Some("1.0"));
        assert_eq!(newer("v0.1.10", "0.1.9").as_deref(), Some("0.1.10"), "numbers, not letters");
        for same_or_older in ["v0.1.1", "0.1.1", "v0.1.0", "0.1", "v0.0.9"] {
            assert_eq!(newer(same_or_older, "0.1.1"), None, "{same_or_older}");
        }
        assert_eq!(newer("v0.1", "0.1.0"), None, "a missing number counts as 0");
    }

    #[test]
    fn a_tag_that_is_not_a_plain_version_is_never_shown() {
        for odd in [
            "", "v", "latest", "v0.2.0-beta", "0.2.0 ", " 0.2.0", "v0.2.0\n", "0..2", "1", "1.2.3.4.5", "v1.2.x", "9999999.0.0", "v0.2.0/../../x", "0.2.0?x=1", "٠.٢.٠", "-1.2.3", "+1.2.3",
            "<b>9.9.9</b>",
        ] {
            assert_eq!(newer(odd, "0.1.0"), None, "{odd:?}");
        }
    }

    #[test]
    fn a_version_is_past_the_skipped_one_only_when_newer_and_a_skipped_one_that_is_no_version_counts_as_none() {
        assert!(!past("0.3.0", "0.3.0"));
        assert!(!past("0.2.0", "0.3.0"));
        assert!(!past("0.3", "0.3.0"), "0.3 and 0.3.0 are the same");
        assert!(!past("0.3.0", "v0.3"));
        assert!(past("0.3.1", "0.3.0"));
        assert!(past("0.3.0", ""));
        assert!(past("0.3.0", "junk"));
    }

    #[test]
    fn the_made_up_version_for_a_picture_is_newer() {
        for current in ["0.1.1", "0.9.99", "1.0", "2.3.4.5"] {
            assert!(newer(&made_up_newer(current), current).is_some(), "{current}");
        }
    }

    #[test]
    fn the_places_are_fixed_and_on_github() {
        assert!(LATEST.starts_with("https://api.github.com/repos/bryan-inagaki/code-alert/"));
        assert!(PAGE.starts_with("https://github.com/bryan-inagaki/code-alert/"));
        assert_eq!(FEED, "https://github.com/bryan-inagaki/code-alert/releases/latest/download/appcast.xml");
        assert_eq!(ARCHIVES, "https://github.com/bryan-inagaki/code-alert/releases/download/");
    }

    #[test]
    fn an_archive_is_fetched_only_from_this_projects_releases() {
        assert!(archive_ok("https://github.com/bryan-inagaki/code-alert/releases/download/v99.0.0/Code-Alert-99.0.0.zip"));
        let long = format!("{ARCHIVES}{}", "a".repeat(300 - ARCHIVES.len()));
        assert_eq!(long.len(), 300);
        assert!(archive_ok(&long), "300 characters is allowed");
        for bad in [
            "",
            ARCHIVES,
            "http://github.com/bryan-inagaki/code-alert/releases/download/v99.0.0/Code-Alert-99.0.0.zip",
            "https://example.com/bryan-inagaki/code-alert/releases/download/v99.0.0/Code-Alert-99.0.0.zip",
            "https://github.com.evil.example/bryan-inagaki/code-alert/releases/download/v99.0.0/x.zip",
            "https://github.com/someone-else/code-alert/releases/download/v99.0.0/Code-Alert-99.0.0.zip",
            "https://github.com/bryan-inagaki/other-repo/releases/download/v99.0.0/Code-Alert-99.0.0.zip",
            "https://github.com/bryan-inagaki/code-alert/releases/download/v99.0.0/x@evil.example/a.zip",
            "https://github.com/bryan-inagaki/code-alert/releases/download/../../../evil/a.zip",
            "https://github.com/bryan-inagaki/code-alert/releases/download/%2e%2e/a.zip",
            "https://github.com/bryan-inagaki/code-alert/releases/download/v99.0.0\\a.zip",
            "https://github.com/bryan-inagaki/code-alert/releases/download/v99.0.0/a b.zip",
            "https://github.com/bryan-inagaki/code-alert/releases/download/v99.0.0/a\nb.zip",
            "https://github.com/bryan-inagaki/code-alert/releases/download/v99.0.0/a\u{7f}b.zip",
            " https://github.com/bryan-inagaki/code-alert/releases/download/v99.0.0/a.zip",
        ] {
            assert!(!archive_ok(bad), "{bad:?}");
        }
        assert!(!archive_ok(&format!("{long}a")), "301 characters is too long");
    }
}
