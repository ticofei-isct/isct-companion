import { useState } from "react";
import {
  Checkbox,
  ErrorBanner,
  Modal,
  SegmentedControl,
  Select,
  UiButton,
} from "../../components/ui";
import { t, type MessageKey } from "../../i18n";
import type {
  FinderRowView,
  RequiredCourse,
  RequiredCourses,
  RequiredStatus,
} from "../../generated/persistence";
import { errorText } from "../../lib/error-text";
import { classLabel, clashText, scheduleText } from "../../lib/course-query";
import type { TermId } from "../../lib/model";
import { requiredCourses } from "../../platform/finder-query";
import { useViewQuery } from "../../platform/view-query";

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
};

const statusText = (course: RequiredCourse) =>
  course.status === "planned"
    ? `${t("courses.added")} · ${course.terms.map((term) => term.replace("-", " ")).join(" / ")}`
    : course.status === "open"
      ? ""
      : t(STATUS[course.status]);

/** A department's required courses, added to the year on screen at once. Core
 * picks the classes and leaves out what is passed or planned. */
export function RequiredCoursesDialog({
  term,
  close,
  add,
}: {
  term: TermId;
  close: () => void;
  add: (rows: FinderRowView[]) => Promise<unknown>;
}) {
  const [department, setDepartment] = useState<string | null>(null);
  const [level, setLevel] = useState<number | null>(null);
  const [choices, setChoices] = useState<Record<string, Choice>>({});
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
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
  const chosenClass = (course: RequiredCourse) =>
    course.classes.find(
      (row) =>
        row.course.id === (choices[course.code]?.classId ?? course.picked),
    );
  const included = (course: RequiredCourse) =>
    course.status === "open" && (choices[course.code]?.on ?? course.suggested);
  const rows = (view?.courses ?? [])
    .filter(included)
    .flatMap((course) => chosenClass(course) ?? []);
  const submit = async () => {
    setSaving(true);
    setError("");
    try {
      await add(rows);
      close();
    } catch (reason) {
      setError(errorText(reason));
      setSaving(false);
    }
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
        <ul aria-busy={query.pending}>
          {view?.courses.map((course) => {
            const row = chosenClass(course);
            return (
              <li key={course.code}>
                <Checkbox
                  checked={included(course)}
                  disabled={course.status !== "open" || saving}
                  onCheckedChange={(on) =>
                    choose(course.code, { on: on === true })
                  }
                  label={row?.course.title ?? course.title}
                  description={[
                    course.code,
                    row && row.course.quarters.join(" "),
                    row && scheduleText(row.course),
                    statusText(course),
                  ]
                    .filter(Boolean)
                    .join(" · ")}
                />
                {course.status === "open" && course.classes.length > 1 && (
                  <Select
                    aria-label={t("courses.required.class", {
                      title: course.title,
                    })}
                    value={row?.course.id ?? null}
                    disabled={saving}
                    onChange={(classId) => choose(course.code, { classId })}
                    data={course.classes.map(({ course: item }) => ({
                      value: item.id,
                      label: classLabel(item),
                    }))}
                  />
                )}
                {course.status === "open" && row && row.clashes.length > 0 && (
                  <small className="requiredClash">
                    {clashText(row.clashes)}
                  </small>
                )}
              </li>
            );
          })}
        </ul>
        <div className="sheetActions">
          <UiButton type="button" className="button" onClick={close}>
            {t("common.cancel")}
          </UiButton>
          <UiButton
            type="button"
            className="button primary"
            disabled={!rows.length || saving || query.pending}
            onClick={() => void submit()}
          >
            {t("courses.required.add", { count: rows.length })}
          </UiButton>
        </div>
      </div>
    </Modal>
  );
}
