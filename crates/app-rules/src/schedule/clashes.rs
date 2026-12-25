//! What meets at once over some quarters, grouped so that one choice
//! settles a clash wherever it recurs: the year's clash list and a
//! semester's registration on 教務Web read it.
use crate::error::RuleError;
use crate::rooms::Rooms;
use crate::schedule::occurrence::{clash, planning_week, Occurrence};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
#[cfg(feature = "ts")]
use ts_rs::TS;

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub struct ClashSlot {
    pub term_id: String,
    pub day: u8,
    pub start_time: String,
    pub end_time: String,
}

/// Blocks that meet at once, keyed by course id (an event of the person's
/// own by its block id), with every slot they do so in.
pub(crate) struct ClashSet {
    pub(crate) members: BTreeMap<String, Occurrence>,
    pub(crate) slots: Vec<ClashSlot>,
}

/// What clashes in `terms`, the first quarter's first: the registered,
/// chosen and attending courses and the person's events that `keep` lets
/// in. A candidate is only weighed and clashes with nothing, and blocks that
/// are all events are no clash of the plan. The same courses often clash
/// twice a week and in two quarters: one set, so one choice settles all of
/// it.
pub(crate) fn clash_sets(
    workspace: &Value,
    terms: &[String],
    keep: impl Fn(&Occurrence) -> bool,
) -> Result<Vec<ClashSet>, RuleError> {
    let mut found: Vec<ClashSet> = Vec::new();
    for term in terms {
        for day in planning_week(workspace, &Rooms::default(), term)?.days {
            let kept = day.blocks.into_iter().filter(&keep).collect();
            for blocks in overlapping(kept)? {
                let slot = ClashSlot {
                    term_id: term.clone(),
                    day: day.day,
                    start_time: blocks[0].start_time.clone(),
                    end_time: blocks.iter().map(ends).max().unwrap_or_default().into(),
                };
                let members: BTreeMap<_, _> = blocks
                    .into_iter()
                    .map(|block| {
                        let key = block.course_id.clone().unwrap_or_else(|| block.id.clone());
                        (key, block)
                    })
                    .collect();
                if members.len() < 2 || members.values().all(|b| b.course_id.is_none()) {
                    continue;
                }
                match found
                    .iter_mut()
                    .find(|known| known.members.keys().eq(members.keys()))
                {
                    Some(known) => known.slots.push(slot),
                    None => found.push(ClashSet {
                        members,
                        slots: vec![slot],
                    }),
                }
            }
        }
    }
    Ok(found)
}

/// When a block ends on its own day.
fn ends(block: &Occurrence) -> &str {
    if block.end_time <= block.start_time {
        "24:00"
    } else {
        &block.end_time
    }
}

/// A day's blocks, those that clash with each other together, as the
/// timetable marks them (`clash`).
fn overlapping(blocks: Vec<Occurrence>) -> Result<Vec<Vec<Occurrence>>, RuleError> {
    let mut groups = Vec::<Vec<Occurrence>>::new();
    for block in blocks {
        let mut joined = Vec::new();
        for index in (0..groups.len()).rev() {
            let mut meets = false;
            for other in &groups[index] {
                meets = meets || clash(other, &block)?;
            }
            if meets {
                joined.splice(0..0, groups.remove(index));
            }
        }
        joined.push(block);
        groups.push(joined);
    }
    Ok(groups)
}
