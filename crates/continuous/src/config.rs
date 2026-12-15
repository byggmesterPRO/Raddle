use notify::EventKindMask;

/// The events worth a look at the file; opening a file or changing its attributes is not, where the platform tells.
pub(crate) const KINDS: EventKindMask = EventKindMask::CREATE
    .union(EventKindMask::REMOVE)
    .union(EventKindMask::MODIFY_DATA)
    .union(EventKindMask::MODIFY_NAME);
/// How many changes are shown one by one, as gradle's `SHOW_INDIVIDUAL_CHANGES_LIMIT`.
pub(crate) const SHOWN: usize = 3;
