//! A year's plan as the planner weighs it: what each quarter adds up to,
//! the clashes as choices (the courses that share a slot, and for each draft
//! the ways out of it), and where each draft can move.
use crate::error::RuleError;
use crate::finder::catalog::FinderCatalog;
use crate::finder::clash::{FinderClash, Timetable};
use crate::finder::contracts::FinderRowView;
use crate::finder::personal::{recommendation, FinderPersonal};
use crate::finder::required::meet_together;
use crate::finder::Recommendation;
use crate::rooms::Rooms;
use crate::schedule::alternation;
use crate::schedule::course_scope::planned_courses;
use crate::schedule::credits::planned_credits;
use crate::schedule::occurrence::{overlap, planning_week, Occurrence};
use crate::workspace::changes::WorkspaceChange;
use crate::workspace::dates::Term;
use crate::workspace::records::{array, text_or_empty as text, visible};
use crate::workspace::study_profile::{catalog_course_eligibility, CourseEligibilityStatus};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
#[cfg(feature = "ts")]
use ts_rs::TS;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[cfg_attr(feature = "operations", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct YearPlanRequest {
    /// The quarter on screen; every quarter of its year is read, this one
    /// first.
    pub term: String,
}

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub struct YearPlan {
    /// 1Q to 4Q.
    pub quarters: Vec<QuarterPlan>,
    /// Wellness practicals chosen an odd number of times this year.
    pub unpaired: Vec<UnpairedPractical>,
    /// The years of study a course can be planned into, this one among them,
    /// none already over.
    pub years: Vec<i32>,
    pub groups: Vec<ClashGroup>,
    /// Every draft of the year by course id, and where Move puts it.
    pub moves: BTreeMap<String, PlanMove>,
    pub reads: Vec<WorkspaceChange>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub seq: u64,
}

/// What a quarter's plan adds up to: a subject counts its credits once a
/// year, in equal parts in each quarter it meets in, and a wellness
/// practical's class only once paired (`schedule::credits::planned_credits`).
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub struct QuarterPlan {
    pub term_id: String,
    /// Of the courses chosen: registered, or drafts that are not candidates.
    pub credits: f64,
    /// What the candidates would add.
    pub candidate_credits: f64,
    pub candidates: u32,
}

/// A ウェルネス科目 practical (ウェルネス実習, 生涯スポーツ実習, …) chosen an
/// odd number of times this year. A class of one quarter is half its credit
/// and the school grants none for a half alone, so the class left over earns
/// nothing until another pairs it.
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub struct UnpairedPractical {
    /// The subject's code, without the class: `LAW.W121`.
    pub code: String,
    /// Its classes this year, in quarter order.
    pub classes: Vec<PlannedClass>,
}

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub struct PlannedClass {
    pub course_id: String,
    pub title: String,
    pub term_id: String,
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

/// A draft and the quarters it can move to: the same quarter of the other
/// years of study still ahead.
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub struct PlanMove {
    pub draft_term: String,
    pub offering_id: String,
    /// Earliest first.
    pub targets: Vec<MoveTarget>,
    /// Its other classes this year, and what each would still clash with.
    pub classes: Vec<FinderRowView>,
}

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub struct MoveTarget {
    pub term_id: String,
    /// What it would clash with there, each with its quarter. None when the
    /// catalog no longer has the offering, so its times are unknown.
    pub clashes: Option<Vec<FinderClash>>,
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
    /// The quarter its draft can be taken out of or changed in; None for a
    /// course the school placed. Where it moves is `YearPlan::moves`.
    pub draft_term: Option<String>,
    /// Its other classes, and what each would still clash with.
    pub classes: Vec<FinderRowView>,
}

pub fn year_plan(
    workspace: &Value,
    catalog: &FinderCatalog,
    personal: &FinderPersonal,
    request: &YearPlanRequest,
) -> Result<YearPlan, RuleError> {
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
            let chosen = day.blocks.into_iter().filter(|b| b.candidate != Some(true));
            for blocks in overlapping(chosen.collect())? {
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
    let now = Term::parse(text(workspace, "currentTerm")).map_or(year, |term| term.year);
    let credits = planned_credits(workspace, year);
    Ok(YearPlan {
        quarters: credits
            .quarters
            .iter()
            .zip(1..)
            .map(|(planned, quarter)| QuarterPlan {
                term_id: format!("{year}-{quarter}Q"),
                credits: planned.chosen,
                candidate_credits: planned.candidate,
                candidates: planned.candidates,
            })
            .collect(),
        unpaired: credits
            .unpaired
            .into_iter()
            .map(|practical| UnpairedPractical {
                code: practical.code,
                classes: practical
                    .classes
                    .into_iter()
                    .map(|class| PlannedClass {
                        course_id: class.course_id,
                        title: class.title,
                        term_id: class.term_id,
                    })
                    .collect(),
            })
            .collect(),
        years: study_years(workspace, year)
            .filter(|planned| *planned >= now.min(year))
            .collect(),
        groups,
        moves: moves(workspace, catalog, personal, &request.term)?,
        reads: crate::finder::FINDER_READS.to_vec(),
        seq: 0,
    })
}

/// The years a draft can move to: from the current one to the last year of
/// a four-year degree from admission, or two years past the draft's own
/// when the admission year is unknown.
fn study_years(workspace: &Value, draft_year: i32) -> std::ops::RangeInclusive<i32> {
    let now = Term::parse(text(workspace, "currentTerm")).map_or(draft_year, |term| term.year);
    let last = workspace["academicProfile"]["admissionYear"]
        .as_i64()
        .and_then(|year| i32::try_from(year).ok())
        .map_or(draft_year + 2, |admitted| admitted + 3);
    now.min(draft_year)..=last.max(draft_year + 1)
}

/// The year's drafts, each from the quarter on screen when it is planned
/// there, with the quarters it can move to and what it would meet in each.
fn moves(
    workspace: &Value,
    catalog: &FinderCatalog,
    personal: &FinderPersonal,
    term: &str,
) -> Result<BTreeMap<String, PlanMove>, RuleError> {
    let year = Term::parse(term)?.year;
    let prefix = format!("{year}-");
    let today = text(workspace, "currentTerm");
    let years: Vec<i32> = study_years(workspace, year)
        .filter(|y| *y != year)
        .collect();
    // One timetable per year, read from its first quarter: it answers for
    // every quarter of that year.
    let first_quarters: Vec<String> = years.iter().map(|y| format!("{y}-1Q")).collect();
    let tables = years
        .iter()
        .zip(&first_quarters)
        .map(|(year, term)| Ok((*year, Timetable::new(workspace, term)?)))
        .collect::<Result<BTreeMap<_, _>, RuleError>>()?;
    let mut drafts: Vec<_> = array(workspace, "planItems")
        .iter()
        .filter(|row| visible(row) && text(row, "termId").starts_with(&prefix))
        .collect();
    drafts.sort_by_key(|row| text(row, "termId") != term);
    let mut moves = BTreeMap::new();
    for row in drafts {
        let (course_id, offering_id) = (text(row, "courseId"), text(row, "offeringId"));
        if course_id.is_empty() || offering_id.is_empty() || moves.contains_key(course_id) {
            continue;
        }
        let offering = catalog
            .courses
            .iter()
            .find(|c| text(&c.course, "id") == offering_id)
            .map(|c| c.course.as_ref());
        let draft_term = text(row, "termId");
        let quarter = Term::parse(draft_term)?.quarter;
        let targets = tables
            .iter()
            .zip(&first_quarters)
            .map(|((year, table), own)| (format!("{year}-{quarter}Q"), table, own))
            // Quarters already over are not planned any more.
            .filter(|(target, _, _)| today.is_empty() || target.as_str() >= today)
            .filter(|(target, _, _)| {
                offering.is_none_or(|offering| {
                    catalog_course_eligibility(workspace, target, offering).status
                        != CourseEligibilityStatus::Ineligible
                })
            })
            .map(|(term_id, table, own)| {
                let clashes = offering.map(|offering| {
                    let mut found = table.clashes(offering);
                    for clash in &mut found {
                        clash.term_id.get_or_insert_with(|| own.clone());
                    }
                    found
                });
                MoveTarget { term_id, clashes }
            })
            .collect();
        let code = offering.map_or("", |offering| text(offering, "code"));
        moves.insert(
            course_id.to_owned(),
            PlanMove {
                draft_term: draft_term.to_owned(),
                offering_id: offering_id.to_owned(),
                targets,
                classes: other_classes(catalog, personal, course_id, code, offering_id),
            },
        );
    }
    Ok(moves)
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
    let classes = match (draft, &block.course_id) {
        (Some(_), Some(id)) => {
            other_classes(catalog, personal, id, code, offering.unwrap_or_default())
        }
        _ => Vec::new(),
    };
    ClashMember {
        draft_term: draft.map(|_| term.to_owned()),
        offering_id: offering.map(str::to_owned),
        title: block.title,
        code: code.to_owned(),
        recommended: recommendation(&personal.recommended, code).cloned(),
        course_id: block.course_id,
        classes,
    }
}

/// The other classes of a draft's course a person may take, fewest clashes
/// first. The class it would replace leaves the timetable, so it is no clash.
fn other_classes(
    catalog: &FinderCatalog,
    personal: &FinderPersonal,
    course_id: &str,
    code: &str,
    offering: &str,
) -> Vec<FinderRowView> {
    if code.is_empty() {
        return Vec::new();
    }
    let mut seen = BTreeSet::from([offering]);
    let mut classes: Vec<_> = catalog
        .classes(code)
        .into_iter()
        .filter(|class| {
            let id = text(&class.course, "id");
            !personal.ineligible(id) && seen.insert(id)
        })
        .map(|class| {
            let mut row = personal.row(class, Vec::new());
            row.clashes
                .retain(|clash| clash.course_id.as_deref() != Some(course_id));
            row
        })
        .collect();
    classes.sort_by_key(|row| row.clashes.len());
    classes
}
