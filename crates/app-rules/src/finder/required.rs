//! A department's required courses as a year's plan: which are passed or
//! planned already, and for the rest the class that clashes least.
use crate::error::RuleError;
use crate::finder::catalog::{FinderCatalog, FinderDepartment};
use crate::finder::contracts::FinderRowView;
use crate::finder::first_year::{self, FirstYear};
use crate::finder::personal::{
    chosen_department, meet_together, study_guide_rows, weekly, FinderPersonal,
};
use crate::finder::year_plan::trials;
use crate::schedule::course_scope::{course_terms, enrolled_courses, plan_states, PlanState};
use crate::schedule::credits::{grade_terms, passed, total_credits};
use crate::schedule::plan_rows::{offering_quarters, plan_rows};
use crate::school::departments::SyllabusDepartment;
use crate::text::locale::pick;
use crate::workspace::academic_profile::admission_year;
use crate::workspace::changes::WorkspaceChange;
use crate::workspace::dates::Term;
use crate::workspace::records::{array, text_or_empty as text, visible};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashSet};
#[cfg(feature = "ts")]
use ts_rs::TS;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[cfg_attr(feature = "operations", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RequiredCoursesRequest {
    /// The quarter on screen; its academic year is planned.
    pub term: String,
    /// The department, or "first-year" for the first year's courses; the
    /// person's own when absent, and the first year's in their first year.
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
    /// The departments the person's admission year has a study guide for,
    /// after the first year's courses when it has those.
    pub departments: Vec<FinderDepartment>,
    pub department: Option<String>,
    pub levels: Vec<u16>,
    pub level: Option<u16>,
    pub courses: Vec<RequiredCourse>,
    /// The first year's 文系教養 groups, one course of each to take. A group
    /// one of whose courses is passed or planned lists that alone.
    pub groups: Vec<RequiredGroup>,
    /// The table's other courses (選択科目). The guide asks for a number of
    /// credits from the whole table, not for each of them, and states it only
    /// in its PDF.
    pub electives: Vec<RequiredCourse>,
    /// The credits of `electives` passed, and planned from now on or awaiting
    /// their grade.
    pub elective_passed: f64,
    pub elective_planned: f64,
    /// The department's study guide, which states how many credits it asks
    /// for, or the first year's.
    pub guide: Option<String>,
    /// Whose study guide the first year's list follows, while it is shown.
    pub first_year: Option<FirstYearGuide>,
    /// The year whose syllabus each quarter is read from (`catalog_years`).
    pub catalog_years: [u16; 4],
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
    /// The class that clashes least of those still to come with a weekly
    /// time, or the first of the rest for the person to take by hand. Of the
    /// first year's courses only one of a single class is picked.
    pub picked: Option<String>,
    /// Added unless the person says otherwise, and by "Select all": `picked`
    /// is still to come and has a weekly time. Every elective is theirs to
    /// choose.
    pub suggested: bool,
    /// Why a class of `classes` is not picked for the person, by its id.
    pub unready: BTreeMap<String, Unready>,
    /// The guide recommends it (○).
    pub recommended: bool,
    pub credits: f64,
    /// A trial draft of it that its quarter's own syllabus disagrees with:
    /// its course id, to change it to one of `classes`.
    pub trial: Option<String>,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub struct FirstYearGuide {
    /// The admission year of the guide, or the person's when there is none.
    pub year: i32,
    pub basis: GuideBasis,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub enum GuideBasis {
    /// The person's admission year's.
    Own,
    /// The latest one, their admission year being unknown.
    Reference,
    /// None: the list has no first year's courses for their admission year.
    Missing,
}

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub struct RequiredGroup {
    pub kind: LiberalArtsGroup,
    pub courses: Vec<RequiredCourse>,
}

/// The kinds of 文系教養 the first year takes one 100-level course of each.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub enum LiberalArtsGroup {
    Humanities,
    SocialSciences,
    Interdisciplinary,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub enum Unready {
    /// It has no weekly time, as a thesis or a seminar often has not.
    Untimed,
    /// It meets in a quarter begun already.
    Begun,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub enum RequiredStatus {
    Open,
    Passed,
    Planned,
    /// Registered in a quarter that is over, with no grade for it yet: taken,
    /// not open again. Failed there, it is open again.
    Awaiting,
    /// A candidate or a class sat in on holds it from now on: it plans no
    /// credit, but the person has it in mind and keeps its state.
    Held,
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
    let table = FirstYear::of(admission);
    let departments: Vec<_> = std::iter::once(first_year::department(catalog.language))
        .chain(
            SyllabusDepartment::all()
                .iter()
                .filter(|department| guides.contains(department.id.as_str()))
                .map(|department| FinderDepartment::shown(department, catalog.language)),
        )
        .collect();
    let studied = admission
        .and_then(|admitted| u16::try_from(year - admitted + 1).ok())
        .map(|studied| studied.saturating_mul(100));
    let own = workspace
        .pointer("/settings/departmentId")
        .and_then(Value::as_str);
    let department = request
        .department
        .as_deref()
        .or_else(|| (table.is_some() && studied == Some(100)).then_some(first_year::ID))
        .or(own)
        .filter(|id| !id.is_empty())
        .map(str::to_owned);
    let first_year = department.as_deref() == Some(first_year::ID);
    let table = table.filter(|_| first_year);
    // One subject once, though the guide may list it in two groups; a
    // subject required in one is required.
    let mut required = BTreeMap::new();
    let mut electives = BTreeMap::new();
    for row in table.iter().flat_map(|table| &table.required) {
        required.insert(text(row, "code"), row);
    }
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
    // The list plans the second year on; the first year's courses are not
    // the person's to place.
    let levels: BTreeSet<_> = required
        .values()
        .chain(electives.values())
        .filter_map(|row| level_of(row))
        .filter(|level| *level >= 200)
        .collect();
    let level = request
        .level
        .or(studied)
        .filter(|level| levels.contains(level))
        .or_else(|| levels.first().copied());
    required.retain(|_, row| level_of(row) == level);
    electives.retain(|_, row| level_of(row) == level);

    // What is already over does not count as planned: a course registered
    // then awaits that quarter's grade, and failed there is open again.
    let current = text(workspace, "currentTerm");
    let first = format!("{year}-1Q");
    let from = match current {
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
    // A class is picked for the person only while it is still to come and
    // meets weekly; a quarter begun is past registering (`PlanState::new_in`).
    let unready = |row: &FinderRowView| {
        let begun = offering_quarters(&row.course)
            .first()
            .is_some_and(|quarter| {
                PlanState::new_in(workspace, &format!("{year}-{quarter}Q")) == PlanState::Attending
            });
        if begun {
            Some(Unready::Begun)
        } else if weekly(&row.course).next().is_none() {
            Some(Unready::Untimed)
        } else {
            None
        }
    };
    let ready = |row: &FinderRowView| unready(row).is_none();
    let id = |row: &FinderRowView| text(&row.course, "id").to_owned();
    // The subjects each course on the plan and each passed grade names, read
    // once for every subject the guide lists.
    let courses: Vec<_> = array(workspace, "courses")
        .iter()
        .filter(|course| visible(course))
        .map(|course| (course, catalog.subjects_of(text(course, "code"))))
        .collect();
    // The subjects passed, and each subject's quarters with a result, so a
    // course failed once and taken again awaits the new quarter's.
    let grades: Vec<_> = array(workspace, "grades")
        .iter()
        .filter(|grade| visible(grade))
        .filter_map(|grade| Some((grade, passed(grade)?)))
        .collect();
    let passed_subjects: HashSet<_> = grades
        .iter()
        .filter(|(_, pass)| *pass)
        .flat_map(|(grade, _)| catalog.subjects_of(text(grade, "code")))
        .collect();
    let mut decided = HashSet::new();
    for (grade, _) in &grades {
        for term in grade_terms(grade) {
            for subject in catalog.subjects_of(text(grade, "code")) {
                decided.insert((subject, term.clone()));
            }
        }
    }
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
        // The quarters it is planned in from now on, those over it was
        // registered in with no result yet, and whether a candidate or a
        // class sat in on holds it instead.
        let (mut terms, mut awaiting, mut held) = (Vec::new(), Vec::new(), false);
        for course in &mine {
            for term in course_terms(workspace, course) {
                if term.as_str() < current
                    && enrolled_courses(workspace, &term).contains(text(course, "id"))
                {
                    if !subjects
                        .iter()
                        .any(|subject| decided.contains(&(*subject, term.clone())))
                    {
                        awaiting.push(term);
                    }
                    continue;
                }
                if term.as_str() < from {
                    continue;
                }
                if unchosen(course, &term) {
                    held = true;
                } else {
                    terms.push(term);
                }
            }
        }
        for terms in [&mut terms, &mut awaiting] {
            terms.sort();
            terms.dedup();
        }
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
        } else if !awaiting.is_empty() {
            RequiredStatus::Awaiting
        } else if held {
            RequiredStatus::Held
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
        // The classes ready to pick come first; the rest stay to take by hand.
        let mut classes: Vec<_> = allowed
            .iter()
            .map(|class| personal.row(class, Vec::new()))
            .collect();
        classes.sort_by_key(|row| !ready(row));
        let unready = classes
            .iter()
            .filter_map(|row| Some((id(row), unready(row)?)))
            .collect();
        RequiredCourse {
            code: code.to_owned(),
            title: title.to_owned(),
            status,
            terms: if status == RequiredStatus::Awaiting {
                awaiting
            } else {
                terms
            },
            classes,
            picked: None,
            suggested: false,
            unready,
            recommended: text(row, "mark") == "recommended",
            credits: total_credits(row),
            trial,
        }
    };
    let ready_count =
        |course: &RequiredCourse| course.classes.iter().take_while(|row| ready(row)).count();
    let language = catalog.language.code();
    let mut courses: Vec<_> = required
        .into_iter()
        .map(|(code, row)| course(code, row))
        .collect();
    // A first-year course has a class for each group of students, which the
    // person picks: only a course of one class comes picked, and they are
    // listed by quarter.
    let first_year_classes = |courses: &mut Vec<RequiredCourse>| {
        for course in courses.iter_mut() {
            if let [class] = &course.classes[..] {
                course.picked = Some(id(class));
            }
        }
        courses.sort_by_cached_key(|course| {
            let quarters = course
                .classes
                .iter()
                .map(|row| offering_quarters(&row.course));
            quarters.min()
        });
    };
    if first_year {
        first_year_classes(&mut courses);
    } else {
        let open: Vec<_> = courses
            .iter()
            .enumerate()
            .filter(|(_, course)| course.status == RequiredStatus::Open)
            .map(|(index, course)| (index, &course.classes[..ready_count(course)]))
            .collect();
        for (index, class) in least_clashing(&open, language) {
            let course = &mut courses[index];
            course.picked = Some(id(&course.classes[class]));
            course.suggested = true;
        }
        // With no class to come at a weekly time, the first waits for the
        // person's tick; `unready` says why.
        for course in courses
            .iter_mut()
            .filter(|course| course.status == RequiredStatus::Open && course.picked.is_none())
        {
            course.picked = course.classes.first().map(id);
        }
    }
    // A course passed, planned or awaiting its grade meets its group. One to
    // change does not: the person may take another of the group in its place.
    let met = |course: &RequiredCourse| {
        matches!(
            course.status,
            RequiredStatus::Passed | RequiredStatus::Planned | RequiredStatus::Awaiting
        )
    };
    let groups = table
        .iter()
        .flat_map(|table| &table.groups)
        .map(|group| {
            let listed = group.courses.iter();
            let mut courses: Vec<_> = listed.map(|row| course(text(row, "code"), row)).collect();
            if courses.iter().any(met) {
                courses.retain(met);
            }
            first_year_classes(&mut courses);
            RequiredGroup {
                kind: group.kind,
                courses,
            }
        })
        .collect();
    // An elective is weighed against the timetable alone: the person takes
    // some of them, not all.
    let mut electives: Vec<_> = electives
        .into_iter()
        .map(|(code, row)| course(code, row))
        .collect();
    for course in electives
        .iter_mut()
        .filter(|course| course.status == RequiredStatus::Open)
    {
        let ready = &course.classes[..ready_count(course)];
        let picked = least_clashing(&[(0, ready)], language)
            .first()
            .map(|(_, class)| id(&course.classes[*class]))
            .or_else(|| course.classes.first().map(id));
        course.picked = picked;
    }
    let sum = |statuses: &[RequiredStatus]| {
        electives
            .iter()
            .filter(|course| statuses.contains(&course.status))
            .map(|course| course.credits)
            .sum::<f64>()
    };
    let guide = department.as_deref().and_then(|department| {
        array(workspace, "departments")
            .iter()
            .filter(|row| visible(row))
            .filter(|row| {
                admission.is_none_or(|year| row["admissionYear"].as_i64() == Some(year.into()))
            })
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
    let guide = guide.or_else(|| Some(table?.source.first()?.url.clone()));
    let first_year_guide = match (table, admission) {
        _ if !first_year => None,
        (Some(table), admitted) => Some(FirstYearGuide {
            year: table.admission_year,
            basis: if admitted.is_some() {
                GuideBasis::Own
            } else {
                GuideBasis::Reference
            },
        }),
        (None, Some(year)) => Some(FirstYearGuide {
            year,
            basis: GuideBasis::Missing,
        }),
        (None, None) => None,
    };
    Ok(RequiredCourses {
        departments,
        department,
        levels: levels.into_iter().collect(),
        level,
        courses,
        groups,
        elective_passed: sum(&[RequiredStatus::Passed]),
        elective_planned: sum(&[RequiredStatus::Planned, RequiredStatus::Awaiting]),
        electives,
        guide,
        first_year: first_year_guide,
        catalog_years: catalog.years,
        reads: crate::finder::FINDER_READS.to_vec(),
        seq: 0,
    })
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
