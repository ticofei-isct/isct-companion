import { useState } from "react";
import { Button, ErrorBanner } from "../../components/ui";
import { t } from "../../i18n";
import type {
  RegistrationCourse,
  SemesterRegistration,
} from "../../generated/persistence";
import { DAYS } from "../../lib/course-query";
import type { TermId } from "../../lib/model";
import { useScheduleQuery } from "../../platform/core-query";
import { ClashSlots } from "./ClashPanel";
import { PlanningPanel } from "./CoursePanel";

const slotOf = (course: RegistrationCourse) => {
  const quarters = course.terms.map((term) => term.slice(5, 6)).join("–");
  const [first, last] = course.periods ?? [];
  return course.day && first !== undefined
    ? `${quarters}Q ${DAYS[course.day - 1]}${first}-${last}`
    : `${quarters}Q ${t("timetable.intensiveUnscheduled")}`;
};

/** Registering the semester of `term` on 教務Web, as Core sees it: the
 * clashes to settle first, else the chosen courses the app adds there. Core
 * checks the clashes again when adding starts; the person confirms (本登録)
 * on 教務Web. */
export function RegistrationPanel({
  term,
  close,
  openClashes,
  register,
}: {
  term: TermId;
  close: () => void;
  openClashes: () => void;
  register: () => Promise<void>;
}) {
  const query = useScheduleQuery<SemesterRegistration>({
    kind: "semesterRegistration",
    term,
  });
  const [starting, setStarting] = useState(false);
  const found = query.value;
  const clashes = found?.clashes ?? [];
  const courses = found?.courses ?? [];
  const start = async () => {
    setStarting(true);
    try {
      await register();
    } finally {
      setStarting(false);
    }
  };
  return (
    <PlanningPanel
      title={t("courses.registration.title", {
        year: term.slice(0, 4),
        semester: (found?.terms ?? []).map((id) => id.slice(5)).join("–"),
      })}
      subtitle={
        found && !clashes.length
          ? t("courses.registration.count", { count: courses.length })
          : ""
      }
      close={close}
      foot={
        found &&
        (clashes.length ? (
          <Button onClick={openClashes}>{t("courses.clashGroups.open")}</Button>
        ) : courses.length ? (
          <Button loading={starting} onClick={() => void start()}>
            {t("courses.registration.add")}
          </Button>
        ) : null)
      }
    >
      {query.error && (
        <ErrorBanner onRetry={query.retry}>{query.error}</ErrorBanner>
      )}
      {clashes.length > 0 && <p>{t("courses.registration.clashes")}</p>}
      {clashes.map((clash) => (
        <section
          key={`${clash.slots[0]?.termId}:${clash.titles.join(":")}`}
          className="clashGroup"
        >
          <ClashSlots slots={clash.slots} />
          <ul>
            {clash.titles.map((title) => (
              <li key={title}>
                <b>{title}</b>
              </li>
            ))}
          </ul>
        </section>
      ))}
      {found && !clashes.length && !courses.length && (
        <p>{t("courses.registration.none")}</p>
      )}
      {!clashes.length && courses.length > 0 && (
        <>
          <p>{t("courses.registration.explain")}</p>
          <section className="clashGroup">
            <ul>
              {courses.map((course) => (
                <li key={course.courseId}>
                  <div className="clashMember">
                    <b>{course.title}</b>
                    <small>{course.code}</small>
                  </div>
                  <small>{slotOf(course)}</small>
                </li>
              ))}
            </ul>
          </section>
        </>
      )}
    </PlanningPanel>
  );
}
