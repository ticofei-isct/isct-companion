import { useState } from "react";
import {
  Checkbox,
  ErrorBanner,
  Modal,
  SegmentedControl,
  Select,
  Tag,
  UiButton,
} from "../../components/ui";
import { t, type MessageKey } from "../../i18n";
import type {
  FinderRowView,
  RequiredCourse,
  RequiredCourses,
  RequiredStatus,
} from "../../generated/persistence";
import { useSubmissionGuard } from "../../components/use-submission-guard";
import { creditCount, termLabel } from "../../lib/academic";
import { classLabel, clashText, scheduleText } from "../../lib/course-query";
import type { TermId } from "../../lib/model";
import { requiredCourses } from "../../platform/finder-query";
import { useViewQuery } from "../../platform/view-query";
import { OfficialLink } from "../../components/ExternalLink";

type Choice = { on?: boolean; classId?: string };

const levelLabel = (level: number) =>
  level === 200
    ? t("courses.required.level.200")
    : level === 300
      ? t("courses.required.level.300")
      : t("courses.required.level.other", { level });

const STATUS: Record<
  Exclude<RequiredStatus, "open" | "planned">,
  MessageKey
> = {
  passed: "courses.required.passed",
  ineligible: "courses.required.ineligible",
  notOffered: "courses.required.notOffered",
  needsChange: "courses.required.needsChange",
};

const statusText = (course: RequiredCourse) =>
  course.status === "planned"
    ? `${t("courses.added")} · ${course.terms.map(termLabel).join(" / ")}`
    : course.status === "open"
      ? ""
      : t(STATUS[course.status]);

/** A trial draft to change takes one of the year's classes; the rest pick
 * among theirs when there is more than one. */
const choosesClass = (course: RequiredCourse) =>
  course.status === "needsChange"
    ? course.classes.length > 0
    : course.status === "open" && course.classes.length > 1;

/** A department's required courses, added to the year on screen at once, and
 * the rest of its table to choose among. Core picks the classes and leaves
 * out what is passed or planned; an elective waits for the person's tick. A
 * trial draft its quarter's syllabus disagrees with changes class here, and
 * the second and third years' courses can be tried at once. */
export function RequiredCoursesDialog({
  term,
  close,
  add,
  changeClass,
  tryYears,
  openWeb,
}: {
  term: TermId;
  close: () => void;
  add: (rows: FinderRowView[]) => Promise<unknown>;
  /** Makes a trial draft (`RequiredCourse.trial`) a draft of this class. */
  changeClass: (courseId: string, offeringId: string) => Promise<unknown>;
  /** Tries the department's required courses in the years of study they
   * belong to (`RequiredPlan`). */
  tryYears: (department: string | null) => Promise<unknown>;
  /** Opens the department's study guide, which states the credits it asks
   * for. */
  openWeb: (url: string) => void;
}) {
  const [department, setDepartment] = useState<string | null>(null);
  const [level, setLevel] = useState<number | null>(null);
  const [choices, setChoices] = useState<Record<string, Choice>>({});
  const { busy: saving, error, run } = useSubmissionGuard();
  const query = useViewQuery<RequiredCourses>(
    ["requiredCourses", term, department, level],
    async () => {
      const value = await requiredCourses({ term, department, level });
      return { value, reads: value.reads, seq: value.seq };
    },
  );
  const view = query.value;
  const choose = (code: string, choice: Choice) =>
    setChoices((current) => ({
      ...current,
      [code]: { ...current[code], ...choice },
    }));
  const chosenClass = (course: RequiredCourse) => {
    const id = choices[course.code]?.classId ?? course.picked;
    return id
      ? course.classes.find((row) => row.course.id === id)
      : course.status === "needsChange"
        ? course.classes[0]
        : undefined;
  };
  const included = (course: RequiredCourse) =>
    course.status === "open" && (choices[course.code]?.on ?? course.suggested);
  // Core lists a subject once: an elective is never also required.
  const rows = [...(view?.courses ?? []), ...(view?.electives ?? [])]
    .filter(included)
    .flatMap((course) => chosenClass(course) ?? []);
  const submit = () =>
    void run(async () => {
      await add(rows);
      close();
    });
  /** One course of either list: ticked to add, with the class to add. */
  const item = (course: RequiredCourse) => {
    const row = chosenClass(course);
    const title = row?.course.title ?? course.title;
    return (
      <li key={course.code}>
        <Checkbox
          checked={included(course)}
          disabled={course.status !== "open" || saving}
          onCheckedChange={(on) => choose(course.code, { on: on === true })}
          label={
            course.recommended ? (
              <>
                {title}{" "}
                <Tag tone="accent">{t("courses.required.recommended")}</Tag>
              </>
            ) : (
              title
            )
          }
          description={[
            course.code,
            row && row.course.quarters.join(" "),
            row && scheduleText(row.course),
            statusText(course),
          ]
            .filter(Boolean)
            .join(" · ")}
        />
        {choosesClass(course) && (
          <Select
            aria-label={t("courses.required.class", {
              title: course.title,
            })}
            value={row?.course.id ?? null}
            disabled={saving}
            onChange={(classId) => choose(course.code, { classId })}
            data={course.classes.map(({ course: entry }) => ({
              value: entry.id,
              label: classLabel(entry),
            }))}
          />
        )}
        {course.status === "needsChange" && course.trial && row && (
          <UiButton
            type="button"
            className="button"
            disabled={saving}
            onClick={() =>
              void run(() => changeClass(course.trial!, row.course.id))
            }
          >
            {t("courses.required.changeTo")}
          </UiButton>
        )}
        {(course.status === "open" || course.status === "needsChange") &&
          row &&
          row.clashes.length > 0 && (
            <small className="requiredClash">{clashText(row.clashes)}</small>
          )}
      </li>
    );
  };
  return (
    <Modal
      opened
      onClose={close}
      size="lg"
      title={t("courses.required.title", { year: term.slice(0, 4) })}
    >
      <div className="requiredCourses">
        <div className="modalFields">
          <Select
            aria-label={t("courses.required.department")}
            placeholder={t("courses.required.department")}
            value={view?.department ?? null}
            onChange={(id) => {
              setDepartment(id);
              setLevel(null);
            }}
            data={(view?.departments ?? []).map((item) => ({
              value: item.id,
              label: item.name,
            }))}
          />
          {view && view.levels.length > 0 && (
            <SegmentedControl
              aria-label={t("courses.required.level")}
              value={String(view.level)}
              onChange={(value) => setLevel(Number(value))}
              data={view.levels.map((item) => ({
                value: String(item),
                label: levelLabel(item),
              }))}
            />
          )}
        </div>
        {(error || query.error) && (
          <ErrorBanner onRetry={error ? undefined : query.retry}>
            {error || query.error}
          </ErrorBanner>
        )}
        {view && !view.courses.length && (
          <p className="requiredNote">
            {view.department
              ? t("courses.required.none")
              : t("courses.required.chooseDepartment")}
          </p>
        )}
        <ul aria-busy={query.pending}>{view?.courses.map(item)}</ul>
        {view && view.electives.length > 0 && (
          <section className="requiredElectives">
            <h3>{t("courses.required.electives")}</h3>
            <p className="requiredNote">
              {t("courses.required.electivesHint")}
            </p>
            <p className="requiredNote">
              {t("courses.required.electiveCredits", {
                passed: creditCount(view.electivePassed),
                planned: creditCount(view.electivePlanned),
              })}
              {view.guide && (
                <>
                  {" · "}
                  <OfficialLink
                    url={view.guide}
                    label={t("courses.required.guide")}
                    openWeb={openWeb}
                  />
                </>
              )}
            </p>
            <ul aria-busy={query.pending}>{view.electives.map(item)}</ul>
          </section>
        )}
        <div className="sheetActions">
          <UiButton
            type="button"
            className="button"
            title={t("courses.required.tryYearsHint")}
            disabled={!view?.department || saving || query.pending}
            onClick={() =>
              void run(async () => {
                await tryYears(view?.department ?? null);
                close();
              })
            }
          >
            {t("courses.required.tryYears")}
          </UiButton>
          <UiButton type="button" className="button" onClick={close}>
            {t("common.cancel")}
          </UiButton>
          <UiButton
            type="button"
            className="button primary"
            disabled={!rows.length || saving || query.pending}
            onClick={submit}
          >
            {t("courses.required.add", { count: rows.length })}
          </UiButton>
        </div>
      </div>
    </Modal>
  );
}
