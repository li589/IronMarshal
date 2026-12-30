//! Remembered sectors, not live targets; bounded and saved with the Bot.

use crate::*;

const CAPACITY: usize = 24;
const TTL_FRAMES: i64 = 5400;
static MEM_CELL: [AtomicI64; CAPACITY] = [const { AtomicI64::new(0) }; CAPACITY];
static MEM_FRAME: [AtomicI64; CAPACITY] = [const { AtomicI64::new(-100000) }; CAPACITY];
static MEM_POWER: [AtomicI64; CAPACITY] = [const { AtomicI64::new(0) }; CAPACITY];
pub(crate) static MEM_RECORDED: AtomicI64 = AtomicI64::new(0);
pub(crate) static MEM_CLEARED: AtomicI64 = AtomicI64::new(0);

pub(crate) fn mem_record(cell: Cell, power: i64) {
    let frame = i64::from(frame());
    let mut oldest = 0usize;
    for i in 0..CAPACITY {
        if ld(&MEM_CELL[i]) != 0 && distance2(Cell(ld(&MEM_CELL[i])), cell) <= 36 {
            st(&MEM_FRAME[i], frame);
            st(&MEM_POWER[i], power);
            return;
        }
        if ld(&MEM_FRAME[i]) < ld(&MEM_FRAME[oldest]) {
            oldest = i;
        }
    }
    st(&MEM_CELL[oldest], cell.0);
    st(&MEM_FRAME[oldest], frame);
    st(&MEM_POWER[oldest], power);
    st(&MEM_RECORDED, ld(&MEM_RECORDED) + 1);
}
pub(crate) fn mem_target(frame: i64) -> Option<Cell> {
    if !STAGE3_MEM_ON {
        return None;
    }
    let mut best: Option<Cell> = None;
    let mut best_power = -1i64;
    for i in 0..CAPACITY {
        let age = frame - ld(&MEM_FRAME[i]);
        if ld(&MEM_CELL[i]) == 0 || age > TTL_FRAMES {
            if ld(&MEM_CELL[i]) != 0 && age > TTL_FRAMES {
                st(&MEM_CELL[i], 0);
                st(&MEM_CLEARED, ld(&MEM_CLEARED) + 1);
            }
            continue;
        }
        if ld(&MEM_POWER[i]) > best_power {
            best_power = ld(&MEM_POWER[i]);
            best = Some(Cell(ld(&MEM_CELL[i])));
        }
    }
    best
}
pub(crate) fn mem_power_near(target: Cell, frame: i64) -> i64 {
    if !STAGE3_MEM_ON {
        return 0;
    }
    let mut sum = 0i64;
    for i in 0..CAPACITY {
        let age = frame - ld(&MEM_FRAME[i]);
        if ld(&MEM_CELL[i]) != 0 && age <= TTL_FRAMES && distance2(Cell(ld(&MEM_CELL[i])), target) <= 625
        {
            sum += ld(&MEM_POWER[i]) * (TTL_FRAMES - age.max(0)) / TTL_FRAMES;
        }
    }
    sum
}
