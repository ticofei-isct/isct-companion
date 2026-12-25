use super::*;
use app_rules::error::{Coded, ErrorCode};
use app_rules::schedule::registration::SemesterClash;

fn course(code: &str) -> RegistrationCourse {
    RegistrationCourse {
        course_id: format!("course-{code}"),
        offering_id: "202602431".into(),
        code: code.into(),
        title: "Synthetic".into(),
        terms: vec!["2026-3Q".into(), "2026-4Q".into()],
        day: Some(1),
        periods: Some([3, 4]),
    }
}

fn semester(courses: Vec<RegistrationCourse>) -> SemesterRegistration {
    SemesterRegistration {
        terms: vec!["2026-3Q".into(), "2026-4Q".into()],
        courses,
        clashes: Vec::new(),
    }
}

#[test]
fn a_semester_that_clashes_or_is_not_plain_course_rows_starts_nothing() {
    assert!(semester_guide(&semester(vec![course("CSC.T273")])).is_ok());
    // Core checked the clashes, and the shell showed them; a stale or
    // skipped check still never starts adding.
    let mut clashing = semester(vec![course("CSC.T273")]);
    clashing.clashes.push(SemesterClash {
        slots: Vec::new(),
        titles: vec!["A".into(), "B".into()],
    });
    let refused = semester_guide(&clashing).unwrap_err();
    assert_eq!(
        (refused, refused.code()),
        (GuideError::Clashes, ErrorCode::RegistrationClashes)
    );
    assert_eq!(
        semester_guide(&semester(Vec::new())).unwrap_err(),
        GuideError::NothingToAdd
    );
    let mut bad = course("CSC.T273");
    bad.offering_id = "javascript".into();
    for row in [bad, course("CSC.T273\n"), course("")] {
        assert_eq!(
            semester_guide(&semester(vec![row])).unwrap_err(),
            GuideError::InvalidItem
        );
    }
    let many = (0..41).map(|_| course("X")).collect();
    assert_eq!(
        semester_guide(&semester(many)).unwrap_err(),
        GuideError::TooManyCourses
    );
}

#[test]
fn each_registration_is_its_own_run_with_its_queue_as_data() {
    let mut intensive = course("LAS.A101");
    intensive.terms = vec!["2026-3Q".into()];
    intensive.day = None;
    let registration = semester(vec![course("A</script>"), intensive]);
    let (first, again) = (
        semester_guide(&registration).unwrap(),
        semester_guide(&registration).unwrap(),
    );
    // Progress a page kept for an earlier run is never picked up.
    assert_ne!(first.run, again.run);
    let page = script(&first).unwrap();
    assert!(page.contains(r#""code":"A</script>""#));
    assert!(page.contains(r#""slot":"3-4Q 月3-4""#));
    assert!(page.contains(r#""slot":"3Q 集中""#));
    assert!(page.contains(&format!("const run = \"{}\";", first.run)));
    assert!(!page.contains("__QUEUE__") && !page.contains("__RUN__"));
    assert!(script(&Guide::default()).is_none());
}

/// The page presses buttons now, so what it may press is the guarantee:
/// every press goes through one guard, and the guard refuses whatever
/// confirms, checks, releases or takes a course out.
#[test]
fn the_page_presses_only_through_its_guard_and_never_confirms() {
    let script = script(&semester_guide(&semester(vec![course("CSC.T273")])).unwrap()).unwrap();
    for forbidden in [
        "__doPostBack",
        "submit(",
        "requestSubmit",
        "fetch(",
        "$.ajax",
        "XMLHttpRequest",
    ] {
        assert!(!script.contains(forbidden), "{forbidden}");
    }
    assert_eq!(script.matches(".click(").count(), 1, "one press, guarded");
    let guard = script
        .lines()
        .find_map(|line| line.trim().strip_prefix("const DANGER = /"))
        .and_then(|rest| rest.strip_suffix("/i;"))
        .unwrap();
    let danger = regex::Regex::new(&format!("(?i){guard}")).unwrap();
    for label in [
        "本登録",
        "本登録解除",
        "エラーチェック",
        "Error check",
        "削除",
        "取消",
        "キャンセル",
        "Register",
        "Confirm",
        "Delete",
        "ctl00$ContentPlaceHolder1$btnHonTouroku",
    ] {
        assert!(danger.is_match(label), "{label} must never be pressed");
    }
    for label in [
        "追加",
        "選択",
        "検索",
        "Add",
        "Search",
        "チェックした科目を追加",
        "javascript:__doPostBack('ctl00$ContentPlaceHolder1$ctl00$btnAdd__1','')",
    ] {
        assert!(!danger.is_match(label), "{label} is how a course is added");
    }
}
