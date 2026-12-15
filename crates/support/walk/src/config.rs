use glob::MatchOptions;

/// The characters that make a pattern segment a glob rather than a literal name.
pub(crate) const GLOB_CHARACTERS: [char; 3] = ['*', '?', '['];
/// The segment that matches any number of directories.
pub(crate) const ANY_DIRECTORIES: &str = "**";
/// `*` stays within a directory, as it does when gradle's patterns are matched one segment at a time.
pub(crate) const SEGMENTS: MatchOptions = MatchOptions {
    case_sensitive: true,
    require_literal_separator: true,
    require_literal_leading_dot: false,
};
