//! Task-level actions: deploy, recover, scout, and capture neutral oil wells.

mod deploy;
pub(crate) mod expedition;
pub(crate) mod recovery;

pub(crate) use deploy::deploy;
