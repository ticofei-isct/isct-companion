//! The first year's courses, which the departments' tables leave out: those
//! the 2026 study guide requires of every school (表8 系所属に必要な単位 of
//! <https://www.titech.ac.jp/guide/guide_2026/gakubu1/pdf/03.pdf>), and the
//! three groups of 文系教養 it asks one 100-level course of each from (the
//! course table of
//! <https://www.titech.ac.jp/guide/guide_2026/gakubu1/pdf/15.pdf>). They
//! belong with the departments' study guides in Isct-Data, and live here
//! until it carries them.
use crate::finder::catalog::FinderDepartment;
use crate::finder::required::LiberalArtsGroup;
use crate::school::departments::SyllabusDepartment;
use crate::text::locale::{ContentLanguage, Localized};

/// The department the required list takes for the first year.
pub(crate) const ID: &str = "first-year";

/// The admission year whose study guide this is.
pub(crate) const ADMISSION_YEAR: i32 = 2026;

/// 立志プロジェクト, 英語第一〜第四, and the thirteen 理工系教養 courses:
/// 微分積分学第一・演習, 線形代数学第一・演習, 力学基礎1・2, 電磁気学基礎1・2,
/// 無機・有機・量子化学基礎, 化学熱力学基礎, 生命科学基礎第一1・2 and
/// 情報リテラシ第一.
pub(crate) const REQUIRED: [&str; 18] = [
    "LAH.C101", "LAE.E111", "LAE.E112", "LAE.E113", "LAE.E114", "LAS.M101", "LAS.M102", "LAS.P101",
    "LAS.P102", "LAS.P103", "LAS.P104", "LAS.C101", "LAS.C103", "LAS.C105", "LAS.C107", "LAS.B101",
    "LAS.B102", "LAS.I111",
];

/// Each group's courses in the guide's table, but for 社会学Ａ,
/// 教養特論：経営学入門, 教養特論：アメリカ学 and 言語学Ａ, which the
/// syllabus does not list. Its seminars and リベラルアーツ探究ワークショップ
/// do not count.
pub(crate) const GROUPS: [(LiberalArtsGroup, &[&str]); 3] = [
    (
        LiberalArtsGroup::Humanities,
        &[
            "LAH.H101", "LAH.H102", "LAH.H103", "LAH.H104", "LAH.H105", "LAH.H106", "LAH.H107",
            "LAH.H108", "LAH.H110", "LAH.H111", "LAH.H113", "LAH.H115",
        ],
    ),
    (
        LiberalArtsGroup::SocialSciences,
        &[
            "LAH.S101", "LAH.S102", "LAH.S103", "LAH.S105", "LAH.S108", "LAH.S109", "LAH.S110",
            "LAH.S111", "LAH.S112", "LAH.S114", "LAH.S116", "LAH.S117", "LAH.S118", "LAH.S119",
            "LAH.S120",
        ],
    ),
    (
        LiberalArtsGroup::Interdisciplinary,
        &[
            "LAH.T101", "LAH.T102", "LAH.T103", "LAH.T104", "LAH.T105", "LAH.T106", "LAH.T107",
            "LAH.T108", "LAH.T110", "LAH.T111", "LAH.T112", "LAH.T113", "LAH.T114", "LAH.T116",
            "LAH.T117",
        ],
    ),
];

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
