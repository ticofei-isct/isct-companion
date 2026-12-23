import { useRef, useState } from "react";
import { notify } from "../../components/notifications/notify";
import { t } from "../../i18n";
import type { PlanEdit, PlanMove, YearPlan } from "../../generated/persistence";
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
      finderStep.current = await step({
        kind: "add",
        termId,
        offerings: rows.map((row) => row.course),
      });
      // These do not show on the timetable on screen.
      const elsewhere = new Set(
        termId === term ? rows.flatMap((row) => row.elsewhere) : [termId],
      );
      if (elsewhere.size)
        notify.info(
          t("courses.addedToTaughtQuarters", {
            terms: [...elsewhere]
              .sort()
              .map((item) => item.replace("-", " "))
              .join(" / "),
          }),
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
    mark: (courseId: string, title: string, candidate: boolean) =>
      run(
        { kind: "mark", courseId, termId: term, candidate },
        t(candidate ? "courses.candidateMarked" : "courses.candidateChosen", {
          title,
        }),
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
