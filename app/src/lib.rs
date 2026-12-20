//! Shared pieces of Code Alert: the message format between the small bridge
//! helper and the app, the list of supported coding agents, the hook installer,
//! and the rules that turn each agent's hook events into one common shape.

// The modules name this crate the same way whether a front end or the library itself uses them.
extern crate self as code_alert;

pub mod agents;
pub mod codex_review;
pub mod engine;
pub mod ffi;
pub mod installer;
pub mod jump;
pub mod model;
pub mod normalize;
pub mod palette;
pub mod paths;
pub mod present;
pub mod proto;
pub mod respond;
pub mod server;
pub mod settings;
pub mod shared_server;
pub mod sound;
pub mod update;
pub mod wave;
