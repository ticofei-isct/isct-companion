//! A department's required courses as a year's plan: which are passed or
//! planned already, and for the rest the class that clashes least.
use crate::error::RuleError;
use crate::finder::catalog::{FinderCatalog, FinderDepartment};
use crate::finder::contracts::FinderRowView;
use crate::finder::matching::IndexedCourse;
use crate::finder::personal::{study_guide_rows, weekly, FinderPersonal};
use crate::schedule::course_scope::course_terms;
use crate::schedule::credits::passed;
use crate::school::departments::SyllabusDepartment;
use crate::text::locale::pick;
use crate::workspace::changes::WorkspaceChange;
use crate::workspace::dates::Term;
use crate::workspace::records::{array, text_or_empty as text, visible};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
#[cfg(feature = "ts")]
use ts_rs::TS;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[cfg_attr(feature = "operations", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RequiredCoursesRequest {
    /// The quarter on screen; its academic year is planned.
    pub term: String,
    /// The department, the person's own when absent.
    #[serde(default)]
    pub department: Option<String>,
    /// 200 for second-year courses, 300 for third-year ones; the year of
    /// study the planned year is when absent.
    #[serde(default)]
    pub level: Option<u16>,
}

/// The study guide's required courses of one department and level.
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub struct RequiredCourses {
    /// The departments the person's admission year has a study guide for.
    pub departments: Vec<FinderDepartment>,
    pub department: Option<String>,
    pub levels: Vec<u16>,
    pub level: Option<u16>,
    pub courses: Vec<RequiredCourse>,
    pub reads: Vec<WorkspaceChange>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub seq: u64,
}

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub struct RequiredCourse {
    pub code: String,
    pub title: String,
    pub status: RequiredStatus,
    /// The quarters it is planned or taken in already.
    pub terms: Vec<String>,
    /// Its classes in the catalog the year is planned from.
    pub classes: Vec<FinderRowView>,
    /// The class that clashes least.
    pub picked: Option<String>,
    /// Added unless the person says otherwise. A thesis or seminar without a
    /// weekly time is theirs to choose.
    pub suggested: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub enum RequiredStatus {
    Open,
    Passed,
    Planned,
    /// The person may not take it in this year.
    Ineligible,
    /// The catalog has no such course.
    NotOffered,
}

/// Whether two offerings of one year meet at the same time.
pub(crate) fn meet_together(a: &Value, b: &Value) -> bool {
    let quarters = array(b, "quarters");
    array(a, "quarters").iter().any(|q| quarters.contains(q))
        && weekly(a).any(|a| {
            weekly(b).any(|b| {
                let bounds = |slot: &Value| {
                    let at = |index: usize| array(slot, "periods").get(index)?.as_u64();
                    Some((at(0)?, at(1)?))
                };
                a["day"] == b["day"]
                    && matches!((bounds(a), bounds(b)), (Some((a, z)), Some((b, y))) if a <= y && b <= z)
            })
        })
}

pub fn required_courses(
    workspace: &Value,
    catalog: &FinderCatalog,
    personal: &FinderPersonal,
    request: &RequiredCoursesRequest,
) -> Result<RequiredCourses, RuleError> {
    let year = Term::parse(&request.term)?.year;
    let guides: BTreeSet<_> = study_guide_rows(workspace, None)
        .map(|row| text(row, "departmentId"))
        .collect();
    let departments: Vec<_> = SyllabusDepartment::all()
        .iter()
        .filter(|department| guides.contains(department.id.as_str()))
        .map(|department| FinderDepartment::shown(department, catalog.language))
        .collect();
    let own = workspace
        .pointer("/settings/departmentId")
        .and_then(Value::as_str);
    let department = request
        .department
        .as_deref()
        .or(own)
        .filter(|id| !id.is_empty())
        .map(str::to_owned);
    // One subject once, though the guide may list it in two groups.
    let mut required = BTreeMap::new();
    if let Some(department) = &department {
        for row in study_guide_rows(workspace, Some(department)) {
            if text(row, "mark") == "required" {
                required.insert(text(row, "code"), row);
            }
        }
    }
    let level_of = |row: &Value| row["level"].as_u64().and_then(|n| u16::try_from(n).ok());
    let levels: BTreeSet<_> = required.values().filter_map(|row| level_of(row)).collect();
    let studied = workspace
        .pointer("/academicProfile/admissionYear")
        .and_then(Value::as_i64)
        .and_then(|admitted| u16::try_from(i64::from(year) - admitted + 1).ok())
        .map(|studied| studied.saturating_mul(100));
    let level = request
        .level
        .or(studied)
        .filter(|level| levels.contains(level))
        .or_else(|| levels.first().copied());
    required.retain(|_, row| level_of(row) == level);

    // What is already over does not count as planned: a failed course is
    // open again.
    let first = format!("{year}-1Q");
    let from = match text(workspace, "currentTerm") {
        current if !current.is_empty() && current < first.as_str() => current,
        _ => first.as_str(),
    };
    let mut courses = Vec::new();
    for (code, row) in required {
        let subjects = catalog.subjects_of(code);
        let same = |other: &Value| {
            let named = catalog.subjects_of(text(other, "code"));
            named.iter().any(|subject| subjects.contains(subject))
        };
        let classes = catalog.classes(code);
        let allowed: Vec<_> = classes
            .iter()
            .copied()
            .filter(|class| !personal.ineligible(text(&class.course, "id")))
            .collect();
        let mut terms: Vec<_> = array(workspace, "courses")
            .iter()
            .filter(|course| visible(course) && same(course))
            .flat_map(|course| course_terms(workspace, course))
            .filter(|term| term.as_str() >= from)
            .collect();
        terms.sort();
        terms.dedup();
        let status = if array(workspace, "grades")
            .iter()
            .any(|grade| visible(grade) && passed(grade) == Some(true) && same(grade))
        {
            RequiredStatus::Passed
        } else if !terms.is_empty() {
            RequiredStatus::Planned
        } else if classes.is_empty() {
            RequiredStatus::NotOffered
        } else if allowed.is_empty() {
            RequiredStatus::Ineligible
        } else {
            RequiredStatus::Open
        };
        let title = classes.first().map_or_else(
            || pick(row.get("title"), catalog.language).unwrap_or_default(),
            |class| text(&class.course, "title"),
        );
        courses.push((
            RequiredCourse {
                code: code.to_owned(),
                title: title.to_owned(),
                status,
                terms,
                classes: allowed
                    .iter()
                    .map(|class| personal.row(class, Vec::new()))
                    .collect(),
                picked: None,
                suggested: false,
            },
            allowed,
        ));
    }
    let open: Vec<_> = courses
        .iter()
        .enumerate()
        .filter(|(_, (course, _))| course.status == RequiredStatus::Open)
        .map(|(index, (course, classes))| (index, classes.as_slice(), course.classes.as_slice()))
        .collect();
    let picks = least_clashing(&open, catalog.language.code());
    for (index, class) in picks {
        let (course, classes) = &mut courses[index];
        let class = &classes[class].course;
        course.picked = Some(text(class, "id").to_owned());
        course.suggested = weekly(class).next().is_some();
    }
    Ok(RequiredCourses {
        departments,
        department,
        levels: levels.into_iter().collect(),
        level,
        courses: courses.into_iter().map(|(course, _)| course).collect(),
        reads: crate::finder::FINDER_READS.to_vec(),
        seq: 0,
    })
}

/// One class of each course: the one that meets the fewest courses, on the
/// timetable or picked here, then one taught in the content language. Each
/// pick is judged again against the others until none moves.
fn least_clashing(
    open: &[(usize, &[&IndexedCourse], &[FinderRowView])],
    language: &str,
) -> Vec<(usize, usize)> {
    let mut picks: Vec<Option<usize>> = vec![None; open.len()];
    // Three rounds settle a department's list; a tie never moves a pick, so
    // more would only repeat.
    for _ in 0..3 {
        for course in 0..open.len() {
            let (_, classes, rows) = open[course];
            let score = |class: usize| {
                let offering = &classes[class].course;
                let placed = rows[class].clashes.iter().filter(|c| c.course_id.is_some());
                let picked = picks.iter().enumerate().filter(|(other, pick)| {
                    *other != course
                        && pick.is_some_and(|pick| {
                            meet_together(offering, &open[*other].1[pick].course)
                        })
                });
                let foreign = text(offering, "instructionLanguage") != language;
                (placed.count() + picked.count(), foreign)
            };
            let best = (0..classes.len()).min_by_key(|class| score(*class));
            picks[course] = best;
        }
    }
    open.iter()
        .zip(picks)
        .filter_map(|((index, ..), pick)| Some((*index, pick?)))
        .collect()
}
