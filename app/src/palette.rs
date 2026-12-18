//! The colours the engine names in what it hands the app, as red, green and blue. The app keeps
//! the colours of its own surfaces and buttons.

type Rgb = [u8; 3];

// Neutral greys: no blue cast and no warm one.
pub const TEXT: Rgb = [242, 243, 245];
pub const DIM: Rgb = [163, 166, 173];
pub const FAINT: Rgb = [128, 132, 140];
/// Waiting for the person.
pub const NEED: Rgb = [255, 212, 82];
/// Errors and "deny".
pub const CORAL: Rgb = [251, 113, 133];
// The states, in the colours of "Tide": the sea while it works, the sun when it needs you, the sky when done.
/// An agent or subagent at work.
pub const WORK: Rgb = [63, 208, 194];
/// Finished.
pub const DONE: Rgb = [140, 200, 255];

/// What working sessions are told apart by: each one's wave moves in its own colour, and its
/// subagents share it. The first is the sea colour above. None is close to the colours that mean
/// "needs you", "failed" or "finished": sea, violet, lime, magenta, deep blue, green, pink, silver.
pub const TINTS: [Rgb; 8] =
    [WORK, [167, 139, 250], [163, 230, 53], [232, 121, 249], [99, 132, 255], [74, 222, 128], [249, 128, 198], [214, 222, 235]];
