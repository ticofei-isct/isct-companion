//! Registering a semester on 教務Web: the chosen courses the app adds there,
//! and the clashes it waits for the person to settle first. 教務Web takes a
//! semester at once (1Q with 2Q, 3Q with 4Q), so a course running through
//! both quarters is added once.
use crate::error::RuleError;
use crate::schedule::clashes::{clash_sets, ClashSlot};
use crate::schedule::course_scope::{plan_states, PlanState};
use crate::schedule::occurrence::scheduled_courses;
use crate::schedule::plan_rows::{plan_rows, OfferingId, PlanRows};
use crate::workspace::dates::Term;
use crate::workspace::records::{array, text_or_empty as text};
use serde::Serialize;
use serde_json::Value;
#[cfg(feature = "ts")]
use ts_rs::TS;

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub struct SemesterRegistration {
    /// The semester's two quarters, 1Q and 2Q or 3Q and 4Q.
    pub terms: Vec<String>,
    /// The chosen drafts of the quarters not over yet, each once: what the
    /// app adds on 教務Web. A registered course is there already; a
    /// candidate is only weighed and a class sat in on is never registered.
    pub courses: Vec<RegistrationCourse>,
    /// The courses that meet at once in those quarters, registered, chosen
    /// and attending alike. Adding waits until there are none.
    pub clashes: Vec<SemesterClash>,
}

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub struct RegistrationCourse {
    pub course_id: String,
    /// The nine-digit offering 教務Web lists it under that year; empty when
    /// unknown, as for a course planned from an earlier year's syllabus,
    /// which 教務Web finds by its code.
    pub offering_id: String,
    pub code: String,
    pub title: String,
    /// The quarters of the semester it is chosen in.
    pub terms: Vec<String>,
    /// Its first weekly meeting: 1 = Monday; none for an intensive course.
    pub day: Option<u8>,
    /// The first and last period of that meeting.
    pub periods: Option<[u8; 2]>,
}

#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "camelCase")]
pub struct SemesterClash {
    pub slots: Vec<ClashSlot>,
    /// The courses that meet at once.
    pub titles: Vec<String>,
}

/// The semester `term` belongs to, as registering it on 教務Web takes it.
pub fn semester_registration(
    workspace: &Value,
    term: &str,
) -> Result<SemesterRegistration, RuleError> {
    let Term { year, quarter } = Term::parse(term)?;
    let first = if quarter <= 2 { 1 } else { 3 };
    let terms: Vec<String> = [first, first + 1]
        .map(|quarter| format!("{year}-{quarter}Q"))
        .into();
    // A quarter already over takes no new course, and its clashes are past.
    let today = text(workspace, "currentTerm");
    let open: Vec<String> = terms
        .iter()
        .filter(|term| today.is_empty() || term.as_str() >= today)
        .cloned()
        .collect();
    let rows = plan_rows(workspace);
    let mut courses: Vec<RegistrationCourse> = Vec::new();
    for term in &open {
        let states = plan_states(workspace, term);
        for course in scheduled_courses(workspace, term) {
            let id = text(&course, "id");
            if states.get(id) != Some(&PlanState::Planned) || text(&course, "code").is_empty() {
                continue;
            }
            match courses.iter_mut().find(|known| known.course_id == id) {
                Some(known) => known.terms.push(term.clone()),
                None => courses.push(registration_course(&rows, &course, term, year)),
            }
        }
    }
    // Only courses clash here: an event of the person's own is no reason to
    // hold back registration, nor a bridge between two courses that do not
    // meet.
    let clashes = clash_sets(workspace, &open, |block| block.course_id.is_some())?
        .into_iter()
        .map(|set| SemesterClash {
            slots: set.slots,
            titles: set.members.into_values().map(|block| block.title).collect(),
        })
        .collect();
    Ok(SemesterRegistration {
        terms,
        courses,
        clashes,
    })
}

fn registration_course(
    rows: &PlanRows<'_>,
    course: &Value,
    term: &str,
    year: i32,
) -> RegistrationCourse {
    let id = text(course, "id");
    // The course record names its offering, else its draft in the quarter
    // does; only one published for the year is listed on 教務Web then.
    let offering = OfferingId::parse(text(course, "offeringId"))
        .into_iter()
        .chain(
            rows.drafts
                .iter()
                .filter(|draft| draft.course_id == id && draft.term_id == term)
                .filter_map(|draft| draft.offering),
        )
        .find(|offering| i32::from(offering.year()) == year)
        .map_or("", OfferingId::as_str);
    // The term's own meetings, as `scheduled_courses` kept them.
    let meeting = array(course, "meetings").iter().find_map(|meeting| {
        let day = meeting["days"].as_array()?.first()?.as_u64()?;
        let periods: Vec<u8> = array(meeting, "periods")
            .iter()
            .filter_map(|period| period.as_u64().and_then(|p| u8::try_from(p).ok()))
            .collect();
        let (first, last) = (periods.iter().min()?, periods.iter().max()?);
        Some((u8::try_from(day).ok()?, [*first, *last]))
    });
    RegistrationCourse {
        course_id: id.to_owned(),
        offering_id: offering.to_owned(),
        code: text(course, "code").to_owned(),
        title: text(course, "title").to_owned(),
        terms: vec![term.to_owned()],
        day: meeting.map(|(day, _)| day),
        periods: meeting.map(|(_, periods)| periods),
    }
}
