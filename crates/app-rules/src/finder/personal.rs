use crate::error::RuleError;
use crate::finder::catalog::FinderCatalog;
use crate::finder::clash::{FinderClash, Timetable};
use crate::finder::contracts::{FinderRowView, RowStanding};
use crate::finder::matching::{course_level, IndexedCourse};
use crate::finder::Recommendation;
use crate::schedule::credits::{passed, total_credits};
use crate::school::subjects::{printed_codes, SubjectIndex};
use crate::workspace::records::{array, text_or_empty as text, visible};
use crate::workspace::study_profile::{CourseEligibility, CourseEligibilityStatus, PlannedTerm};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    sync::Arc,
};

pub(crate) fn weekly(course: &Value) -> impl Iterator<Item = &Value> {
    array(course, "schedule").iter().filter(|s| {
        text(s, "kind") == "weekly"
            && s.get("day").and_then(Value::as_u64).is_some_and(|v| v > 0)
            && array(s, "periods").len() == 2
    })
}
pub(crate) fn overlap(slot: &Value, from: u64, to: u64) -> bool {
    let p = array(slot, "periods");
    matches!((p.first().and_then(Value::as_u64),p.get(1).and_then(Value::as_u64)),(Some(a),Some(b)) if a<=to && from<=b)
}
/// The study guide's marks for the person's cohort and department
/// (`academicProfile.admissionYear`, `settings.departmentId`), by every code
/// they name: a row's printed `code`, its `codeAlias`, and every other code
/// of the subjects those belong to (`d/ty6xqz`). Matching is exact; a code
/// two rows name keeps the stronger mark.
pub(crate) fn study_guide_marks(
    workspace: &Value,
    subjects: &SubjectIndex,
    eligible: impl Fn(&str) -> bool,
) -> BTreeMap<String, Recommendation> {
    let mut marks: BTreeMap<String, Recommendation> = BTreeMap::new();
    let Some(department) = workspace
        .pointer("/settings/departmentId")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
    else {
        return marks;
    };
    for row in study_guide_rows(workspace, Some(department)) {
        let code = text(row, "code");
        if code.is_empty() || !eligible(code) {
            continue;
        }
        let mark = Recommendation {
            group: text(row, "group").to_string(),
            mark: row
                .get("mark")
                .and_then(Value::as_str)
                .filter(|mark| !mark.is_empty())
                .map(str::to_string),
        };
        let printed =
            std::iter::once(code).chain(array(row, "codeAlias").iter().filter_map(Value::as_str));
        for named in printed.flat_map(|code| subjects.same_subject(code)) {
            let stronger = marks
                .get(named)
                .is_none_or(|kept| mark_strength(Some(&mark)) > mark_strength(Some(kept)));
            if stronger {
                marks.insert(named.to_string(), mark.clone());
            }
        }
    }
    marks
}

/// The study guide's rows for the person's admission year, of one department
/// or of all.
pub(crate) fn study_guide_rows<'a>(
    workspace: &'a Value,
    department: Option<&'a str>,
) -> impl Iterator<Item = &'a Value> {
    let admission = workspace
        .pointer("/academicProfile/admissionYear")
        .and_then(Value::as_i64);
    array(workspace, "recommendedCourses")
        .iter()
        .filter(move |row| {
            row.get("deletedAt").is_none_or(Value::is_null)
                && row.get("missingSince").is_none_or(Value::is_null)
                && department
                    .is_none_or(|chosen| chosen_department(text(row, "departmentId"), chosen))
                && admission.is_none_or(|year| row["admissionYear"].as_i64() == Some(year))
        })
}

/// Whether a study-guide row of `department` is the chosen department's;
/// Settings may hold a scoped id such as "school:ee".
pub fn chosen_department(department: &str, chosen: &str) -> bool {
    !department.is_empty() && (department == chosen || chosen.ends_with(&format!(":{department}")))
}

/// How strongly a mark recommends: required, then recommended, then none.
pub(crate) fn mark_strength(mark: Option<&Recommendation>) -> u8 {
    match mark.and_then(|mark| mark.mark.as_deref()) {
        Some("required") => 2,
        Some("") | None => 0,
        Some(_) => 1,
    }
}

/// The mark of an offering's printed code: the code itself, or either code
/// of one the syllabus prints as `ENT.A635(LAC.A635)`.
pub(crate) fn recommendation<'a>(
    marks: &'a BTreeMap<String, Recommendation>,
    code: &str,
) -> Option<&'a Recommendation> {
    printed_codes(code)
        .into_iter()
        .find_map(|code| marks.get(code))
}

/// What a search reads from the workspace for one term and catalog,
/// whatever is typed: recommendations, the timetable, and each row's
/// eligibility and clashes.
pub struct FinderPersonal {
    pub(crate) current_quarter: u8,
    pub(crate) recommended: BTreeMap<String, Recommendation>,
    /// Catalog rows a search for free slots leaves out: on the timetable
    /// already, or at the same time as a course there.
    pub(crate) taken: Arc<HashSet<String>>,
    eligibility: BTreeMap<String, CourseEligibility>,
    pub(crate) ineligible: usize,
    /// Per catalog row: whether a default search lists it.
    pub(crate) eligible: Vec<bool>,
    /// Only the rows that clash.
    clashes: BTreeMap<String, Vec<FinderClash>>,
    pub(crate) placed_offerings: BTreeSet<String>,
    /// Only the rows not taught in the quarter on screen.
    elsewhere: BTreeMap<String, Vec<String>>,
    /// The rows of a subject the person has passed.
    passed: HashSet<String>,
    /// Whether the person studies for a graduate degree in the term on
    /// screen; none while the study history does not say.
    pub(crate) graduate: Option<bool>,
    /// Only the levels of that programme: no graduate courses for an
    /// undergraduate, no undergraduate ones for a graduate student. A
    /// setting of this device, kept until the person turns it off.
    pub(crate) own_levels: bool,
}
impl FinderPersonal {
    pub fn new(workspace: &Value, catalog: &FinderCatalog, term: &str) -> Result<Self, RuleError> {
        let planned = PlannedTerm::new(workspace, term);
        let recommended = study_guide_marks(workspace, &catalog.subjects, |code| {
            planned.eligibility_of_code(Some(code)).status != CourseEligibilityStatus::Ineligible
        });
        let timetable = Timetable::new(workspace, term)?;
        let courses = || catalog.courses.iter().map(|c| &c.course);
        let eligibility = courses()
            .map(|course| (text(course, "id").to_string(), planned.eligibility(course)))
            .collect::<BTreeMap<_, _>>();
        let ineligible = eligibility
            .iter()
            .filter(|(_, result)| result.status == CourseEligibilityStatus::Ineligible)
            .map(|(id, _)| id.as_str())
            .collect::<HashSet<_>>();
        let eligible = courses()
            .map(|course| !ineligible.contains(text(course, "id")))
            .collect();
        let ineligible = ineligible.len();
        let clashes: BTreeMap<_, _> = courses()
            .map(|course| (text(course, "id").to_owned(), timetable.clashes(course)))
            .filter(|(_, clashes)| !clashes.is_empty())
            .collect();
        let placed_offerings: BTreeSet<_> = courses()
            .filter(|course| timetable.has(course))
            .map(|course| text(course, "id").to_owned())
            .collect();
        let elsewhere = courses()
            .map(|course| (text(course, "id").to_owned(), timetable.elsewhere(course)))
            .filter(|(_, terms)| !terms.is_empty())
            .collect();
        // A candidate is not chosen yet: the slot it holds is still free.
        let with_a_course = clashes
            .iter()
            .filter(|(_, clashes)| clashes.iter().any(chosen_course))
            .map(|(id, _)| id);
        let subjects: HashSet<&str> = array(workspace, "grades")
            .iter()
            .filter(|grade| visible(grade) && passed(grade) == Some(true))
            .flat_map(|grade| catalog.subjects_of(text(grade, "code")))
            .collect();
        let passed = catalog
            .courses
            .iter()
            .filter(|c| {
                catalog
                    .subjects_of(text(&c.course, "code"))
                    .iter()
                    .any(|subject| subjects.contains(subject))
            })
            .map(|c| text(&c.course, "id").to_owned())
            .collect();
        let taken = with_a_course.chain(&placed_offerings).cloned().collect();
        Ok(Self {
            current_quarter: text(workspace, "currentTerm")
                .chars()
                .rev()
                .nth(1)
                .and_then(|c| c.to_digit(10))
                .unwrap_or(1) as u8,
            recommended,
            taken: Arc::new(taken),
            eligibility,
            ineligible,
            eligible,
            clashes,
            placed_offerings,
            elsewhere,
            passed,
            graduate: planned.graduate(),
            own_levels: workspace
                .pointer("/settings/finderOwnLevels")
                .and_then(Value::as_bool)
                == Some(true),
        })
    }
    /// Whether a catalog row is of the person's own programme: 100 to 300
    /// level for an undergraduate, 400 and up for a graduate student. A row
    /// whose level cannot be read, or a person whose programme is unknown,
    /// keeps it.
    pub(crate) fn own_level(&self, c: &IndexedCourse) -> bool {
        match (self.graduate, course_level(&c.course)) {
            (Some(graduate), Some(level)) => graduate == (level >= 400),
            _ => true,
        }
    }

    /// Where a catalog row stands for the plan (`RowStanding`).
    pub(crate) fn standing(&self, c: &IndexedCourse) -> RowStanding {
        let id = text(&c.course, "id");
        if self.ineligible(id) {
            RowStanding::Ineligible
        } else if self.passed.contains(id) {
            RowStanding::Passed
        } else if self.placed_offerings.contains(id) {
            RowStanding::Placed
        } else if self
            .clashes
            .get(id)
            .is_some_and(|clashes| clashes.iter().any(chosen_course))
        {
            RowStanding::Clash
        } else {
            RowStanding::Open
        }
    }
    pub(crate) fn ineligible(&self, id: &str) -> bool {
        self.eligibility
            .get(id)
            .is_some_and(|result| result.status == CourseEligibilityStatus::Ineligible)
    }
    /// One result as its row shows it.
    pub(crate) fn row(&self, c: &IndexedCourse, matched: Vec<String>) -> FinderRowView {
        let id = text(&c.course, "id");
        let code = text(&c.course, "code");
        FinderRowView {
            course: c.course.clone(),
            matched,
            placed: self.placed_offerings.contains(id),
            elsewhere: self.elsewhere.get(id).cloned().unwrap_or_default(),
            clashes: self.clashes.get(id).cloned().unwrap_or_default(),
            credits: total_credits(&c.course),
            eligibility: self
                .eligibility
                .get(id)
                .filter(|result| result.status != CourseEligibilityStatus::Allowed)
                .cloned(),
            recommended: recommendation(&self.recommended, code).cloned(),
            standing: self.standing(c),
        }
    }
}

/// A clash with a course the person chose: not an event of their own, and
/// not a candidate.
fn chosen_course(clash: &FinderClash) -> bool {
    clash.course_id.is_some() && !clash.candidate
}
