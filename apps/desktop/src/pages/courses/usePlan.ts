import { useRef, useState } from "react";
import { notify } from "../../components/notifications/notify";
import { t, type MessageKey } from "../../i18n";
import { CircleCheck, CircleDashed, Eye, type LucideIcon } from "lucide-react";
import type {
  PlanEdit,
  PlanMove,
  PlanState,
  YearPlan,
} from "../../generated/persistence";
import { scheduleText } from "../../lib/course-query";
import { yearPlan, type FinderRowView } from "../../platform/finder-query";
import { useViewQuery } from "../../platform/view-query";
import type { workspaceActions } from "../../store/workspace";
import { editPlan, stepPlan } from "../../store/plan-edits";

/** The year of `term` as Core weighs it: each quarter's credits, the clashes
 * with their ways out, and where each draft can move or change class. One
 * read for the credits bar, the clash list and the course panel. */
export function useYearPlan(term: string, enabled = true) {
  return useViewQuery<YearPlan>(
    ["yearPlan", term],
    async () => {
      const value = await yearPlan({ term });
      return { value, reads: value.reads, seq: value.seq };
    },
    enabled,
  );
}

/** A draft's states, in the order offered: chosen for the plan, kept as a
 * candidate, attended without registering. `label` names the action that
 * sets it, `short` the state itself, `done` what the notice says. */
export const PLAN_STATES = [
  {
    state: "planned",
    label: "timetable.markChosen",
    short: "timetable.planned",
    done: "courses.candidateChosen",
    icon: CircleCheck,
  },
  {
    state: "candidate",
    label: "timetable.markCandidate",
    short: "timetable.candidate",
    done: "courses.candidateMarked",
    icon: CircleDashed,
  },
  {
    state: "attending",
    label: "timetable.markAttending",
    short: "timetable.attending",
    done: "courses.attendingMarked",
    icon: Eye,
  },
] as const satisfies readonly {
  state: PlanState;
  label: MessageKey;
  short: MessageKey;
  done: MessageKey;
  icon: LucideIcon;
}[];

/** The state Core drew a timetable block of a draft in. */
export const blockState = (block: {
  candidate?: boolean | null;
  attending?: boolean | null;
}): PlanState =>
  block.attending ? "attending" : block.candidate ? "candidate" : "planned";

/** What an add put where: each course with the year, quarters and times it
 * landed in, so one added by mistake can be found. */
const addedText = (rows: FinderRowView[], termId: string) => {
  const year = termId.slice(0, 4);
  const [row] = rows;
  return rows.length === 1 && row
    ? t("courses.addedOne", {
        title: row.course.title,
        where: `${year} ${row.course.quarters.join("·")} ${scheduleText(row.course)}`,
      })
    : t("courses.addedMany", {
        count: rows.length,
        titles: rows.map((item) => item.course.title).join("、"),
      });
};

/** What the year's clashes ask for: another class or another year, or no
 * plan. */
export type ClashChoice =
  | {
      kind: "class";
      courseId: string;
      title: string;
      draftTerm: string;
      offeringId: string;
      to: string;
    }
  | {
      kind: "move";
      courseId: string;
      title: string;
      move: PlanMove;
      to: string;
    }
  | { kind: "remove"; courseId: string; title: string; draftTerm: string };

/**
 * Every change the planner makes to the plan. Each is one step of Core's
 * plan history (`editPlan`), so Undo takes it back whole, and each says what
 * it did with an Undo of its own. One `busy` flag covers the step running.
 */
export function usePlanActions(
  mutate: typeof workspaceActions.mutate,
  term: string,
) {
  const [busy, setBusy] = useState(false);
  // The finder's own Undo takes back its last add, and only that.
  const finderStep = useRef<number | null>(null);
  const step = async (edit: PlanEdit, message?: string) => {
    setBusy(true);
    try {
      return await editPlan(mutate, edit, message);
    } finally {
      setBusy(false);
    }
  };
  /** Runs a step from a button: a failure shows, and `then` runs after one
   * that went through. */
  const run = (edit: PlanEdit, message: string, then?: () => void) =>
    void step(edit, message).then(then, notify.error);

  const moved = (title: string, to: string) =>
    t("courses.clashGroups.moved", { title, term: to.replace("-", " ") });
  const actions = {
    busy,
    /** Plans the rows in `termId` (the quarter on screen unless another
     * year is chosen); each lands in its own quarters of that year. */
    add: async (rows: FinderRowView[], termId = term) => {
      finderStep.current = await step(
        { kind: "add", termId, offerings: rows.map((row) => row.course) },
        addedText(rows, termId),
      );
    },
    undoAdd: () => stepPlan(mutate, true, finderStep.current),
    addRequired: (rows: FinderRowView[]) =>
      step(
        { kind: "add", termId: term, offerings: rows.map((row) => row.course) },
        t("courses.required.added", { count: rows.length }),
      ),
    remove: (courseId: string, termId = term, then?: () => void) =>
      run(
        { kind: "remove", courseIds: [courseId], termId },
        t("courses.coursePlanRemoved"),
        then,
      ),
    moveTo: (
      courseId: string,
      title: string,
      move: PlanMove,
      to: string,
      then?: () => void,
    ) =>
      run(
        {
          kind: "replace",
          courseId,
          termId: move.draftTerm,
          offeringId: move.offeringId,
          toTermId: to,
        },
        moved(title, to),
        then,
      ),
    changeClass: (
      courseId: string,
      title: string,
      draftTerm: string,
      offeringId: string,
      to: string,
    ) =>
      run(
        {
          kind: "replace",
          courseId,
          termId: draftTerm,
          offeringId,
          toTermId: draftTerm,
        },
        t("courses.clashGroups.classChanged", { title, to }),
      ),
    mark: (courseId: string, title: string, state: PlanState) =>
      run(
        { kind: "mark", courseId, termId: term, state },
        t(PLAN_STATES.find((item) => item.state === state)!.done, { title }),
      ),
    resolve: (choice: ClashChoice) => {
      const { courseId, title } = choice;
      if (choice.kind === "remove") actions.remove(courseId, choice.draftTerm);
      else if (choice.kind === "class")
        actions.changeClass(
          courseId,
          title,
          choice.draftTerm,
          choice.offeringId,
          choice.to,
        );
      else actions.moveTo(courseId, title, choice.move, choice.to);
    },
  };
  return actions;
}

export type PlanActions = ReturnType<typeof usePlanActions>;
