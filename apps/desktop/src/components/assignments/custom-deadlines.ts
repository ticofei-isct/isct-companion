import { t } from "../../i18n";
import type { Assignment, Course } from "../../lib/model";
import type { ContextAction } from "../ui";

/** What a deadline the person added offers in a list. Absent where nothing
 * may change (the browser preview). */
export type CustomDeadlineActions = {
  /** Opens the editor for a new deadline. */
  add: () => void;
  /** Opens the deadline's link in the built-in browser. */
  open: (url: string) => void;
  edit: (assignment: Assignment) => void;
  setDone: (assignmentId: string, done: boolean) => void;
  /** Deletes it at once; the notice that follows can bring it back. */
  remove: (assignment: Assignment) => void;
};

/** A click opens the deadline's link, as an LMS assignment opens its page,
 * or its editor when it has no link. */
export function openCustomDeadline(
  assignment: Assignment,
  actions: CustomDeadlineActions,
) {
  if (assignment.sourceUrl) actions.open(assignment.sourceUrl);
  else actions.edit(assignment);
}

/** The right-click menu every list gives a deadline the person added; a
 * course's own one opens on its course page as its other work does. */
export function customDeadlineMenu(
  assignment: Assignment,
  actions: CustomDeadlineActions,
  hide?: (assignmentId: string) => void,
): ContextAction[] {
  const done = Boolean(assignment.completedAt);
  const url = assignment.sourceUrl;
  return [
    ...(url
      ? [{ label: t("assignments.openLink"), run: () => actions.open(url) }]
      : []),
    {
      label: t(done ? "assignments.reopen" : "common.done"),
      run: () => actions.setDone(assignment.id, !done),
    },
    { label: t("common.edit"), run: () => actions.edit(assignment) },
    ...(hide && !assignment.hidden
      ? [{ label: t("common.hide"), run: () => hide(assignment.id) }]
      : []),
    {
      label: t("common.delete"),
      danger: true,
      run: () => actions.remove(assignment),
    },
  ];
}

/** The line under a deadline's name: its course (one of the person's, or
 * the catalog course it names), if it has one, and whether it is done. */
export function customDeadlineLabel(
  assignment: Assignment,
  course: Course | undefined,
): string {
  return [
    course?.title ?? assignment.courseTitle,
    assignment.completedAt ? t("common.done") : undefined,
  ]
    .filter(Boolean)
    .join(" · ");
}
