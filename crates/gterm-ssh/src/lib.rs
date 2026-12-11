pub mod client;
pub mod target;

pub use client::{SshClient, SshEvent, SshOp};
pub use target::{ResolvedTarget, SshConfig, SshTarget, expand_home, parse_target, resolve};
