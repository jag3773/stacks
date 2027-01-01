//! What sync decides, without a disk or a network: which files go, what a difference means, how a conflict copy is
//! named, and when git is at work in the same folder.

pub mod conflict;
pub mod filter;
pub mod git_state;
pub mod reconcile;
