//! The first year's courses, which the departments' tables leave out: per
//! admission year, those its study guide requires of every school
//! (立志プロジェクト, 英語第一〜第四 and the 理工系教養 courses), and the
//! three groups of 文系教養 it asks one 100-level course of each from
//! (`first_year.json`, with its sources). The list plans courses, so
//! 情報リテラシ第一 is among them though 系所属's credits (表8) leave it out.
//! The table belongs with the departments' study guides in Isct-Data, and
//! ships here until it carries them.
use crate::finder::catalog::FinderDepartment;
use crate::finder::required::LiberalArtsGroup;
use crate::school::departments::SyllabusDepartment;
use crate::text::locale::{ContentLanguage, Localized};
use serde::Deserialize;
use serde_json::Value;

/// The department the required list takes for the first year.
pub(crate) const ID: &str = "first-year";

/// One admission year's courses, each a row as the departments' tables
/// have it: its code, title and credits.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FirstYear {
    pub admission_year: i32,
    pub source: Vec<Source>,
    pub required: Vec<Value>,
    pub groups: Vec<Group>,
}

#[derive(Deserialize)]
pub(crate) struct Source {
    pub url: String,
}

#[derive(Deserialize)]
pub(crate) struct Group {
    pub kind: LiberalArtsGroup,
    pub courses: Vec<Value>,
}

impl FirstYear {
    /// The table of `admission`, or the latest one when it is unknown. The
    /// file ships inside the binary, so a table that does not parse is a
    /// build defect the first year's tests catch; it reads as empty here.
    pub(crate) fn of(admission: Option<i32>) -> Option<&'static Self> {
        static TABLES: std::sync::OnceLock<Vec<FirstYear>> = std::sync::OnceLock::new();
        let tables = TABLES.get_or_init(|| {
            serde_json::from_str(include_str!("first_year.json")).unwrap_or_default()
        });
        match admission {
            Some(year) => tables.iter().find(|table| table.admission_year == year),
            None => tables.iter().max_by_key(|table| table.admission_year),
        }
    }
}

/// The option that lists them, before the departments.
pub(crate) fn department(language: ContentLanguage) -> FinderDepartment {
    let department = SyllabusDepartment {
        id: ID.to_owned(),
        name: Localized {
            ja: Some("初年次".to_owned()),
            en: Some("First year".to_owned()),
        },
        unit_code: String::new(),
        code_prefix: String::new(),
        scope: None,
    };
    FinderDepartment::shown(&department, language)
}
