//! Credits: an offering's, a term's declared ones, a term's earned ones and
//! a year's planned ones.
use crate::error::RuleError;
use crate::schedule::course_scope::candidate_courses;
use crate::schedule::occurrence::scheduled_courses;
use crate::school::subjects::{half_credit_class, without_class};
use crate::school::syllabus::course_code_key;
use crate::workspace::dates::Term;
use crate::workspace::records::text;
use serde_json::Value;
use std::collections::BTreeMap;

pub(crate) fn declared_term_credits(rows: &[Value], term: &str) -> Result<Option<f64>, RuleError> {
    let term = Term::parse(term)?;
    let year = term.year.to_string();
    let declared: Vec<_> = rows
        .iter()
        .filter(|row| {
            row.get("deletedAt").is_none_or(Value::is_null)
                && row.get("missingSince").is_none_or(Value::is_null)
                && row["quarters"].as_array().is_some_and(|q| {
                    q.iter()
                        .any(|v| v.as_u64() == Some(u64::from(term.quarter)))
                })
                && text(row, "kind") == Some("declared")
                && text(row, "offeringId").is_some_and(|id| id.starts_with(&year))
        })
        .collect();
    if declared.is_empty() {
        return Ok(None);
    }
    let total = declared.iter().fold(0.0, |sum, row| {
        let quarters = row
            .get("quarters")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        if quarters
            .iter()
            .any(|value| value.as_u64() == Some(u64::from(term.quarter)))
            && !quarters.is_empty()
        {
            sum + row
                .get("effectiveCredits")
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
                / quarters.len() as f64
        } else {
            sum
        }
    });
    Ok(Some((total * 100.0).round() / 100.0))
}

/// Published results are the historical credit ledger. Quarter spans share
/// the effective total, as they do on the current declaration page.
pub(crate) fn earned_credits_by_term(rows: &[Value]) -> std::collections::BTreeMap<String, f64> {
    let mut totals = std::collections::BTreeMap::new();
    for row in rows.iter().filter(|r| {
        r.get("deletedAt").is_none_or(Value::is_null)
            && r.get("missingSince").is_none_or(Value::is_null)
    }) {
        let completed = text(row, "completed").unwrap_or("");
        let Some(year) = completed
            .get(..4)
            .filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
        else {
            continue;
        };
        let quarter_text = text(row, "quarter").unwrap_or("");
        let mut quarters: std::collections::BTreeSet<_> = quarter_text
            .chars()
            .filter_map(|c| c.to_digit(10))
            .filter(|q| (1..=4).contains(q))
            .collect();
        if quarter_text.contains(['-', '〜', '～', '–']) && quarters.len() == 2 {
            if let (Some(&first), Some(&last)) = (quarters.first(), quarters.last()) {
                quarters.extend(first..=last);
            }
        }
        if quarters.is_empty() {
            continue;
        }
        // Pending/unknown results do not establish an earned-credit ledger.
        let Some(passed) = passed(row) else {
            continue;
        };
        let credits = row["effectiveCredits"].as_f64().or_else(|| {
            let raw = text(row, "credits")?;
            raw.trim()
                .trim_matches(['[', ']'])
                .split('-')
                .map(|part| part.trim().parse::<f64>())
                .collect::<Result<Vec<_>, _>>()
                .ok()
                .map(|parts| parts.iter().sum())
        });
        let Some(credits) = credits.filter(|v| v.is_finite() && *v >= 0.0) else {
            continue;
        };
        for quarter in &quarters {
            *totals.entry(format!("{year}-{quarter}Q")).or_insert(0.0) += if passed {
                credits / quarters.len() as f64
            } else {
                0.0
            };
        }
    }
    for total in totals.values_mut() {
        *total = (*total * 100.0).round() / 100.0;
    }
    totals
}

/// Whether a grade is a pass; None while it is pending or unknown.
pub(crate) fn passed(grade: &Value) -> Option<bool> {
    let result = text(grade, "result").unwrap_or("").trim();
    if let Some(points) = result.parse::<f64>().ok().filter(|v| v.is_finite()) {
        return Some(points >= 60.0);
    }
    match result {
        "合格" | "認定" | "P" | "Pass" | "認" | "A" | "B" | "C" | "S" => Some(true),
        "不合格" | "不可" | "F" | "Fail" => Some(false),
        _ => None,
    }
}

pub(crate) fn total_credits(course: &Value) -> f64 {
    ["lecture", "exercise", "lab"]
        .iter()
        .map(|key| {
            course
                .pointer(&format!("/credits/{key}"))
                .and_then(Value::as_f64)
                .unwrap_or(0.)
        })
        .sum()
}

/// What one quarter's planned courses add up to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct PlannedCredits {
    /// Of the courses chosen: registered, or drafts that are not candidates.
    pub chosen: f64,
    /// What choosing the candidates would add.
    pub candidate: f64,
    pub candidates: u32,
}

/// A year's planned credits, and the practicals whose classes do not pair.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct YearCredits {
    /// 1Q to 4Q.
    pub quarters: [PlannedCredits; 4],
    pub unpaired: Vec<UnpairedPractical>,
}

/// A wellness practical chosen an odd number of times in one year: one class
/// is left half a credit, which the school does not grant.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct UnpairedPractical {
    /// The subject's code, without the class: `LAW.W121`.
    pub code: String,
    /// Its classes this year, in quarter order.
    pub classes: Vec<PlannedClass>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlannedClass {
    pub course_id: String,
    pub title: String,
    pub term_id: String,
}

/// One subject's classes in a year.
#[derive(Clone, Copy, Debug, Default)]
struct Subject {
    credits: f64,
    /// Its classes are halves of a wellness practical.
    half: bool,
    chosen: u32,
    candidates: u32,
}

impl Subject {
    /// What `classes` of its classes earn: its credits once, and nothing
    /// for a half alone.
    fn earned(self, classes: u32) -> f64 {
        match classes {
            0 => 0.0,
            1 if self.half => 0.0,
            _ => self.credits,
        }
    }
}

/// A year's planned credits, 1Q to 4Q.
///
/// The school grades a subject once, so its classes earn its credits once
/// however many quarters they meet in, and those quarters share them
/// equally, as they share a course that spans them. A wellness practical's
/// class is half its credit, so it earns nothing until a second class pairs
/// it (`half_credit_class`). A candidate adds what choosing it would: nothing
/// for a subject already chosen, the credit for the class that completes a
/// pair.
pub(crate) fn planned_credits(workspace: &Value, year: i32) -> YearCredits {
    struct Meeting {
        quarter: usize,
        subject: String,
        class: PlannedClass,
        credits: f64,
        half: bool,
        candidate: bool,
    }
    let mut meetings = Vec::new();
    for quarter in 0..4 {
        let term = format!("{year}-{}Q", quarter + 1);
        let candidates = candidate_courses(workspace, &term);
        for course in scheduled_courses(workspace, &term) {
            let id = text(&course, "id").unwrap_or_default();
            let code = text(&course, "code").filter(|code| !code.trim().is_empty());
            let split = |kind: &str| course["creditSplit"][kind].as_f64().unwrap_or(0.0);
            meetings.push(Meeting {
                quarter,
                subject: code.map_or_else(
                    || id.to_owned(),
                    |code| course_code_key(without_class(code)),
                ),
                class: PlannedClass {
                    course_id: id.to_owned(),
                    title: text(&course, "title").unwrap_or_default().to_owned(),
                    term_id: term.clone(),
                },
                credits: course["credits"].as_f64().unwrap_or(0.0),
                half: code.is_some_and(|code| {
                    half_credit_class(code, split("lecture"), split("exercise"), split("lab"))
                }),
                candidate: candidates.contains(id),
            });
        }
    }
    let mut subjects = BTreeMap::<&str, Subject>::new();
    for meeting in &meetings {
        let subject = subjects.entry(meeting.subject.as_str()).or_default();
        subject.credits = subject.credits.max(meeting.credits);
        subject.half |= meeting.half;
        if meeting.candidate {
            subject.candidates += 1;
        } else {
            subject.chosen += 1;
        }
    }
    let mut found = YearCredits::default();
    for meeting in &meetings {
        let (Some(subject), Some(quarter)) = (
            subjects.get(meeting.subject.as_str()),
            found.quarters.get_mut(meeting.quarter),
        ) else {
            continue;
        };
        if meeting.candidate {
            quarter.candidates += 1;
            let added = subject.earned(subject.chosen + subject.candidates)
                - subject.earned(subject.chosen);
            quarter.candidate += added / f64::from(subject.candidates);
        } else {
            quarter.chosen += subject.earned(subject.chosen) / f64::from(subject.chosen);
        }
    }
    for quarter in &mut found.quarters {
        quarter.chosen = (quarter.chosen * 100.0).round() / 100.0;
        quarter.candidate = (quarter.candidate * 100.0).round() / 100.0;
    }
    found.unpaired = subjects
        .iter()
        .filter(|(_, subject)| subject.half && subject.chosen % 2 == 1)
        .map(|(subject, _)| UnpairedPractical {
            code: (*subject).to_owned(),
            classes: meetings
                .iter()
                .filter(|meeting| !meeting.candidate && meeting.subject == *subject)
                .map(|meeting| meeting.class.clone())
                .collect(),
        })
        .collect();
    found
}
