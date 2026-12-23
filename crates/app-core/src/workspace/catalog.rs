use super::*;
use app_rules::{
    merge::catalog::{catalog_meetings, catalog_plan_terms, planned_catalog_course},
    text::locale::ContentLanguage,
    workspace::{
        records::string,
        study_profile::{catalog_course_eligibility, ineligibility_message},
    },
};

#[derive(Clone)]
pub(crate) struct CatalogAddReceipt {
    term_id: String,
    offering_ids: Vec<String>,
    /// The plan rows it added or brought back.
    added: Vec<Value>,
    /// The plan rows it took off, as they were left.
    removed: Vec<Value>,
    /// Each course whose note it changed, with the note before.
    notes: Vec<(String, Value)>,
    #[cfg(feature = "agent")]
    pub(crate) placements: Vec<CatalogPlacement>,
}

#[cfg(feature = "agent")]
#[derive(Clone)]
pub(crate) struct CatalogPlacement {
    pub(crate) course_id: String,
    pub(crate) plan_id: String,
    pub(crate) term_id: String,
}

pub(super) fn add_catalog_courses(
    write: &WorkspaceWrite<'_, '_>,
    current: &Value,
    term_id: &str,
    offerings: Vec<Value>,
) -> Result<CatalogAddReceipt, DataError> {
    let offerings = offerings
        .iter()
        .map(|submitted| {
            let id = string(submitted, "id")?;
            write.catalog_row(id)?.ok_or_else(|| {
                DataError::InvalidInput(format!("catalog offering {id} is no longer available"))
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    plan_catalog_courses(write, current, term_id, offerings)
}

/// Takes the draft of `course_id` out of the year of `term_id` and plans
/// `offering_id` in that of `to_term_id`, both or neither. Another class takes
/// the note along unless it has its own.
pub(super) fn replace_catalog_plan(
    write: &WorkspaceWrite<'_, '_>,
    current: &Value,
    (course_id, term_id): (&str, &str),
    (offering_id, to_term_id): (&str, &str),
) -> Result<CatalogAddReceipt, DataError> {
    let note = note_of(write, current, course_id)?;
    let removed = remove_course_plans_from_term(write, current, &[course_id.into()], term_id)?;
    let offerings = vec![serde_json::json!({ "id": offering_id })];
    let mut receipt = add_catalog_courses(write, current, to_term_id, offerings)?;
    let offering = write
        .catalog_row(offering_id)?
        .ok_or("the catalog offering was not found")?;
    let (_, class) = offering_course(write, &offering, validate_term(to_term_id)?.year)?;
    if class != course_id {
        if note.is_string() && note_of(write, current, &class)?.is_null() {
            set_note(write, current, &class, note)?;
            receipt.notes.push((class, Value::Null));
        }
        // The class it left keeps no note of its own once nothing plans it.
        let cleared = forget_unplaced_notes(write, current, &[course_id.into()], &removed)?;
        receipt.notes.extend(cleared);
    }
    receipt.removed = removed;
    Ok(receipt)
}

/// The academic year an offering belongs to (its catalog's, else the year it
/// is planned in) and the course it is planned as.
fn offering_course(
    write: &WorkspaceWrite<'_, '_>,
    offering: &Value,
    plan_year: i32,
) -> Result<(i32, String), DataError> {
    let year = offering
        .get("year")
        .and_then(Value::as_i64)
        .unwrap_or(i64::from(plan_year));
    let year = i32::try_from(year).map_err(|_| "academic year is invalid")?;
    Ok((year, write.offering_course_id(year, string(offering, "id")?)?))
}

/// Plans the offerings beside whatever is on the timetable: an add takes
/// nothing else off it.
pub(crate) fn plan_catalog_courses(
    write: &WorkspaceWrite<'_, '_>,
    current: &Value,
    term_id: &str,
    offerings: Vec<Value>,
) -> Result<CatalogAddReceipt, DataError> {
    let plan_year = validate_term(term_id)?.year;
    let teaching_periods = app_rules::workspace::periods::teaching_periods(current)?;
    for offering in &offerings {
        for plan_term in catalog_plan_terms(offering, term_id) {
            validate_term(&plan_term)?;
            let eligibility = catalog_course_eligibility(current, &plan_term, offering);
            if let Some(message) = ineligibility_message(offering, eligibility) {
                return Err(DataError::InvalidInput(message));
            }
        }
    }
    let language = ContentLanguage::of(current);
    let mut offering_ids = offerings
        .iter()
        .map(|offering| string(offering, "id").map(str::to_string))
        .collect::<Result<Vec<_>, _>>()?;
    offering_ids.sort();
    offering_ids.dedup();
    // Work with persisted plan rows so receipt checks keep the record's own
    // identity and revision even when its course is projected to another id.
    let mut descriptions = write.rows("manual_courses")?;
    let mut plans = write.rows("plan_items")?;
    let mut added = Vec::new();
    #[cfg(feature = "agent")]
    let mut placements = Vec::new();
    for offering in offerings {
        let offering_id = string(&offering, "id")?;
        let (year, course_id) = offering_course(write, &offering, plan_year)?;
        let plan_terms = catalog_plan_terms(&offering, term_id);
        // The quarter the course opens in: the one on screen when it is
        // taught there.
        let home = plan_terms
            .iter()
            .find(|term| *term == term_id)
            .or(plan_terms.first())
            .map_or(term_id, String::as_str);
        let descriptor = app_rules::merge::drafts::description(&descriptions, offering_id);
        let draft = match descriptor {
            Some(previous) => {
                let mut refreshed = previous.clone();
                refreshed["meetings"] = catalog_meetings(&offering, &teaching_periods)?;
                if refreshed["meetings"] != previous["meetings"] {
                    write.put("manual_courses", refreshed, revision(previous))?
                } else {
                    refreshed
                }
            }
            None => {
                let id = format!("catalog-description:{year}:{offering_id}");
                let row =
                    planned_catalog_course(&offering, &id, home, language, &teaching_periods)?;
                write.put("manual_courses", row, Some(0))?
            }
        };
        descriptions.retain(|row| row["id"] != draft["id"]);
        descriptions.push(draft);
        for plan_term in plan_terms {
            let existing = plans.iter().find(|row| {
                is_live(row) && row["termId"] == plan_term && row["offeringId"] == offering_id
            });
            let plan_id = match existing {
                Some(row) => string(row, "id")?.to_owned(),
                None => format!("catalog-plan:{plan_term}:{offering_id}"),
            };
            if existing.is_none() {
                let row = match plans.iter().find(|row| row["id"] == plan_id) {
                    Some(removed) => {
                        let mut revived = removed.clone();
                        revived["courseId"] = json!(course_id);
                        write.put("plan_items", revived, revision(removed))?
                    }
                    None => write.put(
                        "plan_items",
                        json!({"id":plan_id,"kind":"plan-item","termId":plan_term,
                            "courseId":course_id,"offeringId":offering_id,"state":"planned"}),
                        Some(0),
                    )?,
                };
                plans.retain(|row| row["id"] != plan_id);
                plans.push(row.clone());
                added.push(row);
            }
            #[cfg(feature = "agent")]
            placements.push(CatalogPlacement {
                course_id: course_id.clone(),
                plan_id,
                term_id: plan_term,
            });
        }
    }
    Ok(CatalogAddReceipt {
        term_id: term_id.into(),
        offering_ids,
        added,
        removed: Vec::new(),
        notes: Vec::new(),
        #[cfg(feature = "agent")]
        placements,
    })
}

/// Delete every observed draft named by this action, including copies from
/// another device. Their own IDs and revisions are retained for sync.
/// Answers the rows as deleted.
pub(crate) fn remove_catalog_plans<'a>(
    write: &WorkspaceWrite<'_, '_>,
    plans: impl IntoIterator<Item = &'a Value>,
) -> Result<Vec<Value>, DataError> {
    let mut removed = Vec::new();
    for plan in plans {
        if is_live(plan) {
            removed.push(tombstone_plan(write, plan)?);
        }
    }
    Ok(removed)
}

fn tombstone_plan(write: &WorkspaceWrite<'_, '_>, plan: &Value) -> Result<Value, DataError> {
    write
        .delete("plan_items", string(plan, "id")?, revision(plan))?
        .ok_or_else(|| DataError::storage("the catalog plan was not found"))
}

/// Reverses the last `AddCatalogCourses` of this session, provided its
/// affected plans still match the add's result.
pub(super) fn undo_catalog_courses(
    write: &WorkspaceWrite<'_, '_>,
    current: &Value,
    term_id: &str,
    mut offering_ids: Vec<String>,
    receipt: Option<CatalogAddReceipt>,
) -> Result<(), DataError> {
    validate_term(term_id)?;
    offering_ids.sort();
    offering_ids.dedup();
    let receipt = receipt
        .filter(|receipt| receipt.term_id == term_id && receipt.offering_ids == offering_ids)
        .ok_or_else(|| "this add can no longer be undone".to_string())?;
    let plans = write.rows("plan_items")?;
    let unchanged = |row: &Value| plans.contains(row);
    if !receipt.added.iter().chain(&receipt.removed).all(unchanged) {
        return Err("this add can no longer be undone".into());
    }
    remove_catalog_plans(write, &receipt.added)?;
    for row in receipt.removed {
        let expected = revision(&row);
        write.put("plan_items", row, expected)?;
    }
    for (course_id, note) in receipt.notes.into_iter().rev() {
        set_note(write, current, &course_id, note)?;
    }
    Ok(())
}
