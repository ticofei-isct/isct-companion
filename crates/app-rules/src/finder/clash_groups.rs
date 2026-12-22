//! A year's clashes as choices: the courses that share a slot, and for each
//! draft the ways out of it.
use crate::error::RuleError;
use crate::finder::catalog::FinderCatalog;
use crate::finder::contracts::FinderRowView;
use crate::finder::personal::{recommendation, FinderPersonal};
use crate::finder::required::meet_together;
use crate::finder::Recommendation;
use crate::rooms::Rooms;
use crate::schedule::alternation;
use crate::schedule::course_scope::planned_courses;
use crate::schedule::occurrence::{overlap, planning_week, Occurrence};
use crate::workspace::changes::WorkspaceChange;
use crate::workspace::dates::Term;
use crate::workspace::records::{array, text_or_empty as text};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
#[cfg(feature = "ts")]
use ts_rs::TS;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[cfg_attr(feature = "operations", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ClashGroupsRequest {
    /// The quarter on screen; every quarter of its year is read, this one
    /// first.
    pub term: String,
}

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub struct ClashGroups {
    pub groups: Vec<ClashGroup>,
    pub reads: Vec<WorkspaceChange>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub seq: u64,
}

/// The courses and events that meet at once, with every slot they do so in.
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub struct ClashGroup {
    pub slots: Vec<ClashSlot>,
    pub members: Vec<ClashMember>,
    /// Pairs of courses no choice of classes keeps apart in this year.
    pub inseparable: Vec<[String; 2]>,
}

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub struct ClashSlot {
    pub term_id: String,
    pub day: u8,
    pub start_time: String,
    pub end_time: String,
}

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub struct ClashMember {
    /// None for a weekly event of the person's own.
    pub course_id: Option<String>,
    pub offering_id: Option<String>,
    pub title: String,
    pub code: String,
    pub recommended: Option<Recommendation>,
    /// The quarter its draft can be taken out of or moved from; None for a
    /// course the school placed.
    pub draft_term: Option<String>,
    /// The same quarter a year later.
    pub next_term: Option<String>,
    /// Its other classes, and what each would still clash with.
    pub classes: Vec<FinderRowView>,
}

pub fn clash_groups(
    workspace: &Value,
    catalog: &FinderCatalog,
    personal: &FinderPersonal,
    request: &ClashGroupsRequest,
) -> Result<ClashGroups, RuleError> {
    let year = Term::parse(&request.term)?.year;
    let mut terms: Vec<_> = (1..=4)
        .map(|quarter| format!("{year}-{quarter}Q"))
        .collect();
    terms.sort_by_key(|term| *term != request.term);
    // The same courses often clash twice a week and in two quarters: one
    // choice settles all of it.
    let mut found: Vec<(BTreeMap<String, Occurrence>, Vec<ClashSlot>)> = Vec::new();
    for term in &terms {
        for day in planning_week(workspace, &Rooms::default(), term)?.days {
            for blocks in overlapping(day.blocks)? {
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
                    .find(|(known, _)| known.keys().eq(members.keys()))
                {
                    Some((_, slots)) => slots.push(slot),
                    None => found.push((members, vec![slot])),
                }
            }
        }
    }
    let groups = found
        .into_iter()
        .map(|(members, slots)| {
            let term = &slots[0].term_id;
            let planned = planned_courses(workspace, term);
            let members: Vec<_> = members
                .into_values()
                .map(|block| member(workspace, catalog, personal, &planned, term, block))
                .collect();
            let choices: Vec<_> = members
                .iter()
                // 演習 and 実験 meet in turns: sharing a slot need not be a clash.
                .filter(|member| !alternation::is_half(&member.code))
                .filter_map(|member| {
                    let offering = member.offering_id.as_deref()?;
                    let own = catalog
                        .courses
                        .iter()
                        .find(|c| text(&c.course, "id") == offering)?;
                    let others = member.classes.iter().map(|row| row.course.as_ref());
                    let all: Vec<_> = std::iter::once(own.course.as_ref()).chain(others).collect();
                    Some((member, all))
                })
                .collect();
            let mut inseparable = Vec::new();
            for (index, (left, classes)) in choices.iter().enumerate() {
                let subjects = catalog.subjects_of(&left.code);
                for (right, others) in &choices[index + 1..] {
                    // Two classes of one course: only one is needed.
                    let same = catalog
                        .subjects_of(&right.code)
                        .iter()
                        .any(|subject| subjects.contains(subject));
                    let always = classes
                        .iter()
                        .all(|class| others.iter().all(|other| meet_together(class, other)));
                    if let (false, true, Some(left), Some(right)) =
                        (same, always, &left.course_id, &right.course_id)
                    {
                        inseparable.push([left.clone(), right.clone()]);
                    }
                }
            }
            ClashGroup {
                slots,
                members,
                inseparable,
            }
        })
        .collect();
    Ok(ClashGroups {
        groups,
        reads: crate::finder::FINDER_READS.to_vec(),
        seq: 0,
    })
}

/// When a block ends on its own day.
fn ends(block: &Occurrence) -> &str {
    if block.end_time <= block.start_time {
        "24:00"
    } else {
        &block.end_time
    }
}

/// A day's blocks, those that run into each other together.
fn overlapping(blocks: Vec<Occurrence>) -> Result<Vec<Vec<Occurrence>>, RuleError> {
    let mut groups = Vec::<Vec<Occurrence>>::new();
    for block in blocks {
        let mut joined = Vec::new();
        for index in (0..groups.len()).rev() {
            let mut meets = false;
            for other in &groups[index] {
                meets = meets || overlap(other, &block)?;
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

fn member(
    workspace: &Value,
    catalog: &FinderCatalog,
    personal: &FinderPersonal,
    planned: &std::collections::HashSet<&str>,
    term: &str,
    block: Occurrence,
) -> ClashMember {
    let course = array(workspace, "courses")
        .iter()
        .find(|course| course["id"].as_str() == block.course_id.as_deref());
    let code = course.map_or("", |course| text(course, "code"));
    let offering = course.and_then(|course| course["offeringId"].as_str());
    let draft = block.course_id.as_deref().filter(|id| planned.contains(id));
    let mut classes = Vec::new();
    if draft.is_some() && !code.is_empty() {
        let mut seen = BTreeSet::from([offering.unwrap_or_default()]);
        for class in catalog.classes(code) {
            let id = text(&class.course, "id");
            if personal.ineligible(id) || !seen.insert(id) {
                continue;
            }
            let mut row = personal.row(class, Vec::new());
            // The class it would replace leaves the timetable.
            row.clashes
                .retain(|clash| clash.course_id != block.course_id);
            classes.push(row);
        }
        classes.sort_by_key(|row| row.clashes.len());
    }
    let next = Term::parse(term)
        .ok()
        .map(|term| format!("{}-{}Q", term.year + 1, term.quarter));
    ClashMember {
        draft_term: draft.map(|_| term.to_owned()),
        next_term: draft.and(next),
        offering_id: offering.map(str::to_owned),
        title: block.title,
        code: code.to_owned(),
        recommended: recommendation(&personal.recommended, code).cloned(),
        course_id: block.course_id,
        classes,
    }
}
