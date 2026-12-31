//! Persisted counters for the active doctrine; one writer per decision lane.

use crate::*;

pub(crate) static KD_BQUEUE_AT: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static KD_LAST_SLOT: AtomicI64 = AtomicI64::new(-1);
pub(crate) static KD_LAST_SLOT_AT: AtomicI64 = AtomicI64::new(0);
pub(crate) static KD_SKIP_UNTIL: [AtomicI64; SLOTS] = [const { AtomicI64::new(0) }; SLOTS];
pub(crate) static KD_BREADY_SINCE: AtomicI64 = AtomicI64::new(-1);
pub(crate) static KD_DREADY_SINCE: AtomicI64 = AtomicI64::new(-1);
pub(crate) static KD_VQ_AT: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static KD_INF_Q_AT: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static KD_ENG_Q_AT: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static KD_OIL_SCAN_AT: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static KD_HOME_ORDER_AT: AtomicI64 = AtomicI64::new(0);
pub(crate) static KD_SW_ARMY_AT: AtomicI64 = AtomicI64::new(0);
pub(crate) static KD_LAST_ENEMY_BLD: AtomicI64 = AtomicI64::new(0);
pub(crate) static KD_LAST_ENEMY_AT: AtomicI64 = AtomicI64::new(0);
pub(crate) static KD_STUCK_HANDLE: [AtomicI64; 4] = [const { AtomicI64::new(0) }; 4];
pub(crate) static KD_STUCK_CELL: [AtomicI64; 4] = [const { AtomicI64::new(0) }; 4];
pub(crate) static KD_STUCK_SINCE: [AtomicI64; 4] = [const { AtomicI64::new(0) }; 4];
pub(crate) static KD_STUCK_RELEASED: AtomicI64 = AtomicI64::new(0);
pub(crate) static DEPLOY_WAIT_CELL: AtomicI64 = AtomicI64::new(0);
pub(crate) static DEPLOY_WAIT_AT: AtomicI64 = AtomicI64::new(0);
pub(crate) static KD_SCOUT_IDX: AtomicI64 = AtomicI64::new(0);
pub(crate) static KD_SCOUT_DOG_HANDLE: AtomicI64 = AtomicI64::new(0);
pub(crate) static KD_RAIDS: AtomicI64 = AtomicI64::new(0);
pub(crate) static KD_AQ_AT: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static KD_GROUND_AT: AtomicI64 = AtomicI64::new(0);
pub(crate) static KD_BAR_AT: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static KD_NAPSIS_AT: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static KD_YARD_POS: AtomicI64 = AtomicI64::new(0);
pub(crate) static KD_ECO_SCAN_AT: AtomicI64 = AtomicI64::new(-100000);
pub(crate) static KD_ECO_REF_CAP: AtomicI64 = AtomicI64::new(0);
pub(crate) static KD_RESELL_ON: AtomicI64 = AtomicI64::new(0);
pub(crate) static KD_RESELL_CELL: AtomicI64 = AtomicI64::new(0);
pub(crate) static KD_RESELL_HANDLE: AtomicI64 = AtomicI64::new(0);
pub(crate) static KD_RESELL_AT: AtomicI64 = AtomicI64::new(0);
pub(crate) static KD_RESELL_HARV0: AtomicI64 = AtomicI64::new(0);
