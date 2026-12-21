/// Identifies one tab for the lifetime of the browser process.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct TabId(pub u64);
