import { DueChip } from "../../components/DueChip";
import type { Assignment, TermId, Workspace } from "../../lib/model";
import { assignmentRowStatus, submissionLabel } from "../../lib/academic";
import { AssignmentGroupList } from "../../components/assignments/AssignmentGroupList";
import { t } from "../../i18n";
import type { CourseEntry } from "../../features/lms";
import { type TaskView } from "../../platform/core-query";
import type { LectureSearch } from "../../generated/persistence";
import { ContextMenu, UiButton } from "../../components/ui";
import {
  customDeadlineLabel,
  customDeadlineMenu,
  openCustomDeadline,
  type CustomDeadlineActions,
} from "../../components/assignments/custom-deadlines";

export function LectureAssignments({
  data,
  taskView,
  shownTerm,
  search,
  needle,
  entry,
  choose,
  restoreAssignment,
  deadlines,
}: {
  data: Workspace;
  taskView?: TaskView;
  shownTerm: TermId;
  search?: LectureSearch;
  needle: string;
  entry: CourseEntry | null;
  choose: (courseId: string, assignmentId?: string) => void;
  restoreAssignment?: (assignmentId: string) => void;
  /** The person's own deadlines; absent where nothing may change. */
  deadlines?: CustomDeadlineActions;
}) {
  const taskTerm = taskView?.byTerm?.[shownTerm];
  const byAssignment = new Map(data.assignments.map((item) => [item.id, item]));
  const courseById = new Map(data.courses.map((course) => [course.id, course]));
  const matchesWork = (assignment: Assignment) => {
    return Boolean(search?.assignmentIds.includes(assignment.id));
  };
  const workRow = (assignment: Assignment) => {
    const course = courseById.get(assignment.courseId);
    const due = taskView?.deadlines?.[assignment.id];
    const state = taskView?.states?.[assignment.id];
    const { submitted, tone } = assignmentRowStatus(state, due);
    return (
      <ContextMenu
        key={assignment.id}
        actions={
          assignment.custom && deadlines
            ? customDeadlineMenu(assignment, deadlines)
            : []
        }
      >
        <button
          type="button"
          className={`lectureRow${tone}${entry?.assignmentId === assignment.id ? " selected" : ""}`}
          aria-current={
            entry?.assignmentId === assignment.id ? "true" : undefined
          }
          style={{ "--course": course?.color } as React.CSSProperties}
          onClick={() => choose(assignment.courseId, assignment.id)}
        >
          <b>{assignment.title}</b>
          <small>
            {course?.title ?? "LMS"} · {submissionLabel(assignment, t, state)}
          </small>
          {due && (
            <DueChip
              due={due}
              submitted={submitted}
              locale={data.settings.locale}
            />
          )}
        </button>
      </ContextMenu>
    );
  };
  const hiddenRow = (assignment: Assignment) => {
    const course = courseById.get(assignment.courseId);
    return (
      <div
        key={assignment.id}
        className="lectureRow hidden"
        style={{ "--course": course?.color } as React.CSSProperties}
      >
        <b>{assignment.title}</b>
        <small>{course?.title ?? "LMS"}</small>
        <button
          type="button"
          className="textButton"
          onClick={() => restoreAssignment?.(assignment.id)}
        >
          {t("common.restore")}
        </button>
      </div>
    );
  };
  const customRow = (assignment: Assignment) => {
    const course = courseById.get(assignment.courseId);
    const due = taskView?.deadlines?.[assignment.id];
    const { submitted, tone } = assignmentRowStatus(
      taskView?.states?.[assignment.id],
      due,
    );
    return (
      <ContextMenu
        key={assignment.id}
        actions={deadlines ? customDeadlineMenu(assignment, deadlines) : []}
      >
        <button
          type="button"
          className={`lectureRow${tone}`}
          style={{ "--course": course?.color } as React.CSSProperties}
          title={assignment.sourceUrl}
          disabled={!deadlines}
          onClick={() => deadlines && openCustomDeadline(assignment, deadlines)}
        >
          <b>{assignment.title}</b>
          <small>{customDeadlineLabel(assignment, course)}</small>
          {due && (
            <DueChip
              due={due}
              submitted={submitted}
              locale={data.settings.locale}
            />
          )}
        </button>
      </ContextMenu>
    );
  };
  const custom = taskView?.custom.record;
  // The person's own deadlines belong to no quarter, so they follow the
  // shown quarter's work; a search reaches only the quarter's.
  const showCustom = !needle && custom !== undefined;
  return (
    <>
      <AssignmentGroupList
        key={shownTerm}
        groups={taskTerm?.record}
        assignments={byAssignment}
        row={workRow}
        hiddenRow={restoreAssignment ? hiddenRow : undefined}
        matches={needle ? matchesWork : undefined}
        pastLabel={t("lectures.pastDeadline")}
        empty={t(
          needle
            ? "lectures.noMatchingAssignments"
            : "lectures.noAssignmentsThisQuarter",
        )}
      />
      {showCustom && (
        <>
          <div className="deadlineHead">
            <b>{t("assignments.myDeadlines")}</b>
            {deadlines && (
              <UiButton className="textButton" onClick={() => deadlines.add()}>
                + {t("assignments.addDeadline")}
              </UiButton>
            )}
          </div>
          <AssignmentGroupList
            groups={custom}
            assignments={byAssignment}
            row={customRow}
            hiddenRow={restoreAssignment ? hiddenRow : undefined}
            pastLabel={t("lectures.pastDeadline")}
            empty={t("assignments.shownUntilDone")}
          />
        </>
      )}
    </>
  );
}
