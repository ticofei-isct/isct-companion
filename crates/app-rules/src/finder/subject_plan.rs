//! Where each subject stands on the person's record and plan, for the year
//! planned: passed, planned, awaiting its grade, or held by a candidate. Every
//! search and the required list read it from here, so a course stands alike
//! in both, and an add is held to it (`second_class`).
use crate::error::RuleError;
use crate::finder::contracts::RowStanding;
use crate::schedule::course_scope::{course_ids_by_term, enrolled_courses, plan_states, PlanState};
use crate::schedule::grades::{grade_terms, passed};
use crate::schedule::plan_rows::plan_rows;
use crate::school::subjects::SubjectIndex;
use crate::workspace::dates::Term;
use crate::workspace::records::{array, text_or_empty as text, visible};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// One subject, or the subjects of one code merged (`SubjectPlans::of`).
#[derive(Clone, Debug, Default)]
pub(crate) struct SubjectPlan {
    pub(crate) passed: bool,
    /// The quarters it is planned in from the planned year on, or from today
    /// when that is earlier: registered there, or a chosen draft. What is
    /// over does not count as planned.
    pub(crate) planned: Vec<String>,
    /// The quarters over it was registered in with no result there yet:
    /// taken, not open again. Failed there, it is open again.
    pub(crate) awaiting: Vec<String>,
    /// A candidate or a class sat in on holds it from then on: it plans no
    /// credit, but the person has it in mind.
    pub(crate) held: bool,
    /// The person's courses of it.
    pub(crate) courses: Vec<String>,
}

impl SubjectPlan {
    /// How a result of it stands, when its record or plan decides that, and
    /// the quarters that say so.
    pub(crate) fn standing(&self) -> Option<(RowStanding, &[String])> {
        if self.passed {
            Some((RowStanding::Passed, &[]))
        } else if !self.planned.is_empty() {
            Some((RowStanding::Planned, &self.planned))
        } else if !self.awaiting.is_empty() {
            Some((RowStanding::Awaiting, &self.awaiting))
        } else {
            None
        }
    }
}

/// Every subject on the person's record or plan.
#[derive(Debug, Default)]
pub(crate) struct SubjectPlans(HashMap<String, SubjectPlan>);

impl SubjectPlans {
    /// The record and plan as they stand for planning `year`.
    pub(crate) fn new(workspace: &Value, subjects: &SubjectIndex, year: i32) -> Self {
        let mut plans = HashMap::<String, SubjectPlan>::new();
        // Each subject's quarters with a result, so a course failed once and
        // taken again awaits the new quarter's.
        let mut decided = HashMap::<&str, HashSet<String>>::new();
        for grade in array(workspace, "grades").iter().filter(|row| visible(row)) {
            let Some(result) = passed(grade) else {
                continue;
            };
            for subject in subjects.subjects_of(text(grade, "code")) {
                plans.entry(subject.to_owned()).or_default().passed |= result;
                decided
                    .entry(subject)
                    .or_default()
                    .extend(grade_terms(grade));
            }
        }
        let current = text(workspace, "currentTerm");
        let first = format!("{year}-1Q");
        let from = match current {
            current if !current.is_empty() && current < first.as_str() => current,
            _ => first.as_str(),
        };
        let course_subjects: HashMap<_, _> = array(workspace, "courses")
            .iter()
            .filter(|course| visible(course))
            .map(|course| {
                (
                    text(course, "id"),
                    subjects.subjects_of(text(course, "code")),
                )
            })
            .collect();
        for (term, courses) in course_ids_by_term(workspace) {
            let registered = enrolled_courses(workspace, &term);
            let drafts = plan_states(workspace, &term);
            for id in courses {
                let over = term.as_str() < current && registered.contains(id);
                for &subject in course_subjects.get(id).into_iter().flatten() {
                    let plan = plans.entry(subject.to_owned()).or_default();
                    plan.courses.push(id.to_owned());
                    if over {
                        let graded = decided.get(subject).is_some_and(|t| t.contains(&term));
                        if !graded {
                            plan.awaiting.push(term.clone());
                        }
                    } else if term.as_str() >= from {
                        match drafts.get(id) {
                            Some(state) if *state != PlanState::Planned => plan.held = true,
                            _ => plan.planned.push(term.clone()),
                        }
                    }
                }
            }
        }
        for plan in plans.values_mut() {
            for list in [&mut plan.planned, &mut plan.awaiting, &mut plan.courses] {
                list.sort();
                list.dedup();
            }
        }
        Self(plans)
    }

    /// The plan of every subject in `subjects` together, which one code names.
    pub(crate) fn of<'a>(&self, subjects: impl IntoIterator<Item = &'a str>) -> SubjectPlan {
        let mut merged = SubjectPlan::default();
        for plan in subjects
            .into_iter()
            .filter_map(|subject| self.0.get(subject))
        {
            merged.passed |= plan.passed;
            merged.held |= plan.held;
            merged.planned.extend_from_slice(&plan.planned);
            merged.awaiting.extend_from_slice(&plan.awaiting);
            merged.courses.extend_from_slice(&plan.courses);
        }
        for list in [
            &mut merged.planned,
            &mut merged.awaiting,
            &mut merged.courses,
        ] {
            list.sort();
            list.dedup();
        }
        merged
    }
}

/// Why `offerings` are not added to `term` as new classes, if they are not:
/// a person plans one class of a subject (`SubjectIndex::one_class_of`), so
/// two in one add, or one beside a class the plan has for the year already
/// (`SubjectPlan::planned`, as a search shows it), are refused. Another class
/// replaces the planned one instead. A wellness practical's classes count in
/// pairs and are not held to it, and a class already on the plan is no new
/// one.
pub fn second_class(
    workspace: &Value,
    subjects: &SubjectIndex,
    term: &str,
    offerings: &[Value],
) -> Result<Option<String>, RuleError> {
    let rows = plan_rows(workspace);
    let on_plan = |offering: &Value| {
        rows.drafts.iter().any(|draft| {
            draft
                .offering
                .is_some_and(|id| offering["id"] == id.as_str())
        })
    };
    let plans = SubjectPlans::new(workspace, subjects, Term::parse(term)?.year);
    let mut classes = HashMap::new();
    for offering in offerings.iter().filter(|offering| !on_plan(offering)) {
        let code = text(offering, "code");
        let own = subjects.one_class_of(offering);
        if let Some(planned) = plans.of(own.iter().copied()).planned.first() {
            return Ok(Some(format!(
                "{code} is another class of a course planned in {planned}: replace that class instead."
            )));
        }
        for subject in own {
            if let Some(other) = classes.insert(subject, code) {
                return Ok(Some(format!(
                    "{other} and {code} are classes of one course: plan one of them."
                )));
            }
        }
    }
    Ok(None)
}
