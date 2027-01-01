// Version rules for in-app updates.

use std::fmt;

// Field order makes the derived ordering compare major, minor, then patch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Version(pub u64, pub u64, pub u64);

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

// Only canonical MAJOR.MINOR.PATCH. u64 parsing alone would accept "+1" and "01".
fn parse(text: &str) -> Option<Version> {
    let mut parts = text.split('.').map(|part| {
        let canonical =
            part.bytes().all(|b| b.is_ascii_digit()) && (part.len() == 1 || !part.starts_with('0'));
        canonical.then(|| part.parse::<u64>().ok()).flatten()
    });
    let version = Version(parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(version)
}

// Previews and other suffixed tags are never offered as updates.
pub(crate) fn release_tag(tag: &str) -> Option<Version> {
    parse(tag.strip_prefix('v')?)
}

// A preview precedes the final release with the same numbers. A version we
// cannot read is never replaced.
pub(crate) fn newer(current: &str, latest: Version) -> bool {
    let (core, preview) = match current.split_once('-') {
        Some((core, _)) => (core, true),
        None => (current, false),
    };
    parse(core).is_some_and(|core| latest > core || (preview && latest == core))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_final_release_tags_are_accepted() {
        assert_eq!(release_tag("v0.6.0"), Some(Version(0, 6, 0)));
        for bad in [
            "0.6.0",
            "v0.6",
            "v0.6.0.1",
            "v0.6.0-preview.1",
            "v0.6.0+1",
            "v+1.0.0",
            "v1..0",
            "v01.0.0",
            "v",
            "",
            "v99999999999999999999.0.0",
        ] {
            assert_eq!(release_tag(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_newer_versions_are_offered() {
        assert!(newer("0.5.1", Version(0, 5, 2)));
        assert!(newer("0.9.0", Version(0, 10, 0)));
        assert!(newer("0.6.0-preview.1", Version(0, 6, 0)));
        assert!(!newer("0.6.0", Version(0, 6, 0)));
        assert!(!newer("0.6.0", Version(0, 5, 9)));
        assert!(!newer("0.7.0-preview.1", Version(0, 6, 0)));
        assert!(!newer("unknown", Version(9, 0, 0)));
    }

    #[test]
    fn versions_print_without_the_tag_prefix() {
        assert_eq!(Version(0, 6, 0).to_string(), "0.6.0");
    }
}
