//! A department's required courses as a year's plan: which are passed or
//! planned already, and for the rest the class that clashes least; and the
//! years of study they are tried in at once (`required_plan`).
use crate::error::RuleError;
use crate::finder::catalog::{FinderCatalog, FinderDepartment};
use crate::finder::contracts::FinderRowView;
use crate::finder::personal::{
    admission_year, chosen_department, meet_together, study_guide_rows, weekly, FinderPersonal,
};
use crate::finder::year_plan::trials;
use crate::schedule::course_scope::{course_terms, plan_states, PlanState};
use crate::schedule::credits::{passed, total_credits};
use crate::schedule::plan_rows::plan_rows;
use crate::school::departments::SyllabusDepartment;
use crate::text::locale::pick;
use crate::workspace::changes::WorkspaceChange;
use crate::workspace::dates::Term;
use crate::workspace::records::{array, text_or_empty as text, visible};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;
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

/// The study guide's courses of one department and level: the required ones,
/// and the rest of its table, which the person chooses among.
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
    /// The table's other courses (選択科目). The guide asks for a number of
    /// credits from the whole table, not for each of them, and states it only
    /// in its PDF.
    pub electives: Vec<RequiredCourse>,
    /// The credits of `electives` passed, and planned from now on.
    pub elective_passed: f64,
    pub elective_planned: f64,
    /// The department's study guide, which states how many credits it asks for.
    pub guide: Option<String>,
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
    /// weekly time is theirs to choose, and so is every elective.
    pub suggested: bool,
    /// The guide recommends it (○).
    pub recommended: bool,
    pub credits: f64,
    /// A trial draft of it that its quarter's own syllabus disagrees with:
    /// its course id, to change it to one of `classes`.
    pub trial: Option<String>,
    /// A candidate or a class sat in on holds it from now on: it plans no
    /// credit, but the person has it in mind already.
    #[serde(skip)]
    pub held: bool,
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
    /// Planned from an earlier year's syllabus, and its quarter's own differs:
    /// the person changes its class (`RequiredCourse::trial`).
    NeedsChange,
}

pub fn required_courses(
    workspace: &Value,
    catalog: &FinderCatalog,
    personal: &FinderPersonal,
    request: &RequiredCoursesRequest,
) -> Result<RequiredCourses, RuleError> {
    let year = Term::parse(&request.term)?.year;
    let admission = admission_year(workspace);
    let rows: Vec<_> = study_guide_rows(workspace, None).collect();
    let guides: BTreeSet<_> = rows.iter().map(|row| text(row, "departmentId")).collect();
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
    // One subject once, though the guide may list it in two groups; a
    // subject required in one is required.
    let mut required = BTreeMap::new();
    let mut electives = BTreeMap::new();
    if let Some(department) = &department {
        for &row in rows
            .iter()
            .filter(|row| chosen_department(text(row, "departmentId"), department))
        {
            if text(row, "mark") == "required" {
                required.insert(text(row, "code"), row);
            } else {
                electives.insert(text(row, "code"), row);
            }
        }
    }
    electives.retain(|code, _| !required.contains_key(code));
    let level_of = |row: &Value| row["level"].as_u64().and_then(|n| u16::try_from(n).ok());
    let levels: BTreeSet<_> = required
        .values()
        .chain(electives.values())
        .filter_map(|row| level_of(row))
        .collect();
    let studied = admission
        .and_then(|admitted| u16::try_from(i64::from(year) - admitted + 1).ok())
        .map(|studied| studied.saturating_mul(100));
    let level = request
        .level
        .or(studied)
        .filter(|level| levels.contains(level))
        .or_else(|| levels.first().copied());
    required.retain(|_, row| level_of(row) == level);
    electives.retain(|_, row| level_of(row) == level);

    // What is already over does not count as planned: a failed course is
    // open again.
    let first = format!("{year}-1Q");
    let from = match text(workspace, "currentTerm") {
        current if !current.is_empty() && current < first.as_str() => current,
        _ => first.as_str(),
    };
    // A candidate, or a class sat in on without registering, plans nothing:
    // only a registered course or a chosen draft does.
    let unchosen = |course: &Value, term: &str| {
        plan_states(workspace, term)
            .get(text(course, "id"))
            .is_some_and(|state| *state != PlanState::Planned)
    };
    let trials = trials(workspace, &plan_rows(workspace), catalog, year);
    // The subjects each course on the plan and each passed grade names, read
    // once for every subject the guide lists.
    let courses: Vec<_> = array(workspace, "courses")
        .iter()
        .filter(|course| visible(course))
        .map(|course| (course, catalog.subjects_of(text(course, "code"))))
        .collect();
    let passed_subjects: HashSet<_> = array(workspace, "grades")
        .iter()
        .filter(|grade| visible(grade) && passed(grade) == Some(true))
        .flat_map(|grade| catalog.subjects_of(text(grade, "code")))
        .collect();
    let course = |code: &str, row: &Value| {
        let subjects = catalog.subjects_of(code);
        let classes = catalog.classes(code);
        let allowed: Vec<_> = classes
            .iter()
            .copied()
            .filter(|class| !personal.ineligible(text(&class.course, "id")))
            .collect();
        let mine: Vec<_> = courses
            .iter()
            .filter(|(_, named)| named.iter().any(|subject| subjects.contains(subject)))
            .map(|(course, _)| *course)
            .collect();
        let mut terms: Vec<_> = mine
            .iter()
            .flat_map(|course| {
                course_terms(workspace, course)
                    .into_iter()
                    .filter(move |term| term.as_str() >= from && !unchosen(course, term))
            })
            .collect();
        terms.sort();
        terms.dedup();
        let held = mine.iter().any(|course| {
            course_terms(workspace, course)
                .iter()
                .any(|term| term.as_str() >= from && unchosen(course, term))
        });
        let trial = mine
            .iter()
            .map(|course| text(course, "id"))
            .find(|id| {
                trials
                    .get(*id)
                    .is_some_and(|trial| trial.check.needs_change())
            })
            .map(str::to_owned);
        let status = if subjects
            .iter()
            .any(|subject| passed_subjects.contains(subject))
        {
            RequiredStatus::Passed
        } else if trial.is_some() {
            RequiredStatus::NeedsChange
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
            recommended: text(row, "mark") == "recommended",
            credits: total_credits(row),
            trial,
            held,
        }
    };
    let mut courses: Vec<_> = required
        .into_iter()
        .map(|(code, row)| course(code, row))
        .collect();
    let open: Vec<_> = courses
        .iter()
        .enumerate()
        .filter(|(_, course)| course.status == RequiredStatus::Open)
        .map(|(index, course)| (index, course.classes.as_slice()))
        .collect();
    let picks = least_clashing(&open, catalog.language.code());
    for (index, class) in picks {
        let course = &mut courses[index];
        let class = course.classes[class].course.clone();
        course.picked = Some(text(&class, "id").to_owned());
        course.suggested = weekly(&class).next().is_some();
    }
    // An elective is weighed against the timetable alone: the person takes
    // some of them, not all.
    let electives: Vec<_> = electives
        .into_iter()
        .map(|(code, row)| {
            let mut course = course(code, row);
            if course.status == RequiredStatus::Open {
                let open = [(0, course.classes.as_slice())];
                let picked = least_clashing(&open, catalog.language.code())
                    .first()
                    .map(|(_, class)| text(&course.classes[*class].course, "id").to_owned());
                course.picked = picked;
            }
            course
        })
        .collect();
    let sum = |status: RequiredStatus| {
        electives
            .iter()
            .filter(|course| course.status == status)
            .map(|course| course.credits)
            .sum::<f64>()
    };
    let guide = department.as_deref().and_then(|department| {
        array(workspace, "departments")
            .iter()
            .filter(|row| visible(row))
            .filter(|row| admission.is_none_or(|year| row["admissionYear"].as_i64() == Some(year)))
            .find(|row| {
                text(row, "id")
                    .rsplit(':')
                    .next()
                    .is_some_and(|id| chosen_department(id, department))
            })
            .map(|row| text(row, "guidePdf"))
            .filter(|url| !url.is_empty())
            .map(str::to_owned)
    });
    Ok(RequiredCourses {
        departments,
        department,
        levels: levels.into_iter().collect(),
        level,
        courses,
        elective_passed: sum(RequiredStatus::Passed),
        elective_planned: sum(RequiredStatus::Planned),
        electives,
        guide,
        reads: crate::finder::FINDER_READS.to_vec(),
        seq: 0,
    })
}

/// Trying a department's required courses in the years of study they belong
/// to, at once: 200-level ones in the second year, 300-level ones in the
/// third (`required_plan_years`). A level is where they usually go, not a
/// rule; the person moves any of them after.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[cfg_attr(feature = "operations", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RequiredPlanRequest {
    /// The department, the person's own when absent.
    #[serde(default)]
    pub department: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub struct RequiredPlan {
    pub years: Vec<RequiredYear>,
    /// The admission year is not set, so no year of study is known: nothing
    /// is tried until the person sets it.
    pub needs_admission: bool,
    pub reads: Vec<WorkspaceChange>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub seq: u64,
}

/// One year of a `RequiredPlan`, planned from that year's catalog.
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub struct RequiredYear {
    pub year: i32,
    pub level: u16,
    pub state: RequiredYearState,
    /// The class of each open required course that clashes least; each lands
    /// in its own quarters of the year.
    #[cfg_attr(feature = "ts", ts(type = "Array<FinderCourse>"))]
    pub adds: Vec<Arc<Value>>,
    /// Required courses passed, planned, held as a candidate or attended, or
    /// a trial to change already: left as they are.
    pub placed: usize,
    /// Required courses left to the person, by title: none with a weekly
    /// time, none offered, none they may take, or in a quarter already over.
    pub pending: Vec<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub enum RequiredYearState {
    Planned,
    /// The year of study is over: nothing is added to the past.
    Over,
    /// The department's study guide lists no required course of the level.
    NoCourses,
}

/// The years a `RequiredPlan` plans, with the level each takes: the second
/// and third years of study from the admission year, when it is set.
pub fn required_plan_years(workspace: &Value) -> Option<[(i32, u16); 2]> {
    let admitted = admission_year(workspace).and_then(|year| i32::try_from(year).ok())?;
    Some([(admitted + 1, 200), (admitted + 2, 300)])
}

/// One year of a `RequiredPlan`: the required courses of `level` as
/// `required_courses` weighs them for the year, and what of them to add. A
/// course the person has in mind in any way is left alone, and so is
/// anything in the past.
pub fn required_year(
    workspace: &Value,
    catalog: &FinderCatalog,
    personal: &FinderPersonal,
    (year, level): (i32, u16),
    department: Option<String>,
) -> Result<RequiredYear, RuleError> {
    let today = text(workspace, "currentTerm");
    let mut plan = RequiredYear {
        year,
        level,
        state: RequiredYearState::Planned,
        adds: Vec::new(),
        placed: 0,
        pending: Vec::new(),
    };
    if today
        .get(..4)
        .and_then(|now| now.parse::<i32>().ok())
        .is_some_and(|now| year < now)
    {
        plan.state = RequiredYearState::Over;
        return Ok(plan);
    }
    let request = RequiredCoursesRequest {
        term: format!("{year}-1Q"),
        department,
        level: Some(level),
    };
    let found = required_courses(workspace, catalog, personal, &request)?;
    // The guide may have no course of this level: another level is not
    // tried in its place.
    if found.level != Some(level) || found.courses.is_empty() {
        plan.state = RequiredYearState::NoCourses;
        return Ok(plan);
    }
    for course in found.courses {
        let picked = course
            .picked
            .as_deref()
            .and_then(|id| {
                course
                    .classes
                    .iter()
                    .find(|row| text(&row.course, "id") == id)
            })
            .map(|row| Arc::clone(&row.course));
        let begun = |class: &Value| {
            let first = array(class, "quarters")
                .iter()
                .filter_map(Value::as_str)
                .min();
            first.is_some_and(|quarter| format!("{year}-{quarter}").as_str() < today)
        };
        match (course.status, picked) {
            (RequiredStatus::Open, _) if course.held => plan.placed += 1,
            (RequiredStatus::Open, Some(class)) if course.suggested && !begun(&class) => {
                plan.adds.push(class);
            }
            (RequiredStatus::Passed | RequiredStatus::Planned | RequiredStatus::NeedsChange, _) => {
                plan.placed += 1;
            }
            _ => plan.pending.push(course.title),
        }
    }
    Ok(plan)
}

/// One class of each course: the one that meets the fewest courses, on the
/// timetable or picked here, then one taught in the content language. Each
/// pick is judged again against the others for three rounds.
fn least_clashing(open: &[(usize, &[FinderRowView])], language: &str) -> Vec<(usize, usize)> {
    let mut picks: Vec<Option<usize>> = vec![None; open.len()];
    // Three rounds bound the work; they do not promise the fewest clashes.
    // Four courses of two slots each can still lose a clash in a fourth
    // round. The clashes left stay marked on the plan, where the person
    // changes a class by hand.
    for _ in 0..3 {
        for course in 0..open.len() {
            let rows = open[course].1;
            let score = |class: usize| {
                let offering = &rows[class].course;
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
            let best = (0..rows.len()).min_by_key(|class| score(*class));
            picks[course] = best;
        }
    }
    open.iter()
        .zip(picks)
        .filter_map(|((index, ..), pick)| Some((*index, pick?)))
        .collect()
}
