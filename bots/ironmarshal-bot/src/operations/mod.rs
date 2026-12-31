//! Task-level actions: deploy, recover, scout, and capture neutral oil wells.

mod deploy;
pub(crate) mod expedition;
pub(crate) mod orders;
pub(crate) mod recovery;
pub(crate) mod squad;

pub(crate) use deploy::deploy;
