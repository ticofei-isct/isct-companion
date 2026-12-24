import { useRef, useState } from "react";
import { notify } from "../../components/notifications/notify";
import { t, type MessageKey } from "../../i18n";
import type {
  AdoptedDraft,
  PlanEdit,
  PlanMove,
  PlanState,
  RequiredPlan,
  YearChoices,
  YearPlan,
} from "../../generated/persistence";
import {
  classLabel,
  scheduleText,
  type FinderCourse,
} from "../../lib/course-query";
import {
  yearChoices,
  yearPlan,
  type FinderRowView,
} from "../../platform/finder-query";
import { useViewQuery } from "../../platform/view-query";
import type { workspaceActions } from "../../store/workspace";
import { editPlan, stepPlan } from "../../store/plan-edits";
import { termLabel } from "../../lib/academic";

/** What the quarters of `term`'s year add up to, for the credits bar, the
 * years a course can be planned into, and how its trial drafts stand. */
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

/** The clashes of `term`'s year with their ways out, and where each draft can
 * move or change class: one read for the clash list and a draft's panel. Core
 * weighs every other year of study for it, so it is read only while one of
 * them is open. */
export function useYearChoices(term: string, enabled = true) {
  return useViewQuery<YearChoices>(
    ["yearChoices", term],
    async () => {
      const value = await yearChoices({ term });
      return { value, reads: value.reads, seq: value.seq };
    },
    enabled,
  );
}

/** A draft's states, in the order offered: chosen for the plan, kept as a
 * candidate, attended without registering. `short` names the state, as the
 * timetable tags it, and `done` is what the notice says once it is set. */
export const PLAN_STATES = [
  {
    state: "planned",
    short: "timetable.planned",
    done: "courses.candidateChosen",
  },
  {
    state: "candidate",
    short: "timetable.candidate",
    done: "courses.candidateMarked",
  },
  {
    state: "attending",
    short: "timetable.attending",
    done: "courses.attendingMarked",
  },
] as const satisfies readonly {
  state: PlanState;
  short: MessageKey;
  done: MessageKey;
}[];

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

  const adoption = (drafts: AdoptedDraft[]) =>
    step(
      { kind: "adopt", termId: term, drafts },
      t("courses.trial.adopted", { count: drafts.length }),
    );
  const added = (rows: FinderRowView[], termId: string, message: string) =>
    step(
      { kind: "add", termId, offerings: rows.map((row) => row.course) },
      message,
    );
  return {
    busy,
    /** Plans the rows in `termId` (the quarter on screen unless another
     * year is chosen); each lands in its own quarters of that year. */
    add: async (rows: FinderRowView[], termId = term) => {
      finderStep.current = await added(rows, termId, addedText(rows, termId));
    },
    // An add that changed nothing has no step: there is nothing to take
    // back, and an Undo of the top step would take back another edit.
    undoAdd: async () =>
      finderStep.current !== null && stepPlan(mutate, true, finderStep.current),
    addRequired: (rows: FinderRowView[]) =>
      added(rows, term, t("courses.required.added", { count: rows.length })),
    /** Adds what Core tried for each year's required courses, as one step,
     * and says what it added and what it left to the person. */
    tryRequired: async (found: RequiredPlan) => {
      if (found.needsAdmission)
        return notify.info(t("courses.required.needsAdmission"));
      const years = found.years.filter((year) => year.adds.length > 0);
      const count = (each: (year: RequiredPlan["years"][number]) => number) =>
        found.years.reduce((sum, year) => sum + each(year), 0);
      const pending = found.years.flatMap((year) => year.pending);
      const counts = {
        added: count((year) => year.adds.length),
        placed: count((year) => year.placed),
        pending: pending.length,
        years: years
          .map((year) =>
            t("courses.required.triedYear", {
              year: year.year,
              count: year.adds.length,
            }),
          )
          .join(" / "),
      };
      const message = [
        t(
          counts.added
            ? "courses.required.tried"
            : "courses.required.triedNone",
          counts,
        ),
        pending.length > 0 &&
          t("courses.required.pendingTitles", { titles: pending.join("、") }),
      ]
        .filter(Boolean)
        .join(" ");
      if (!years.length) return notify.info(message);
      await step(
        {
          kind: "addMany",
          adds: years.map((year) => ({
            termId: `${year.year}-1Q`,
            offerings: year.adds,
          })),
        },
        message,
      );
    },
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
        t("courses.clashGroups.moved", { title, term: termLabel(to) }),
        then,
      ),
    /** Swaps a draft for another class of its course, in its quarter. */
    changeClass: (
      courseId: string,
      title: string,
      move: PlanMove,
      course: FinderCourse,
    ) =>
      run(
        {
          kind: "replace",
          courseId,
          termId: move.draftTerm,
          offeringId: course.id,
          toTermId: move.draftTerm,
        },
        t("courses.clashGroups.classChanged", {
          title,
          to: classLabel(course),
        }),
      ),
    mark: (courseId: string, title: string, state: PlanState) =>
      run(
        { kind: "mark", courseId, termId: term, state },
        t(PLAN_STATES.find((item) => item.state === state)!.done, { title }),
      ),
    /** Makes trial drafts drafts of their own year's classes, each with its
     * state and note. */
    adopt: (drafts: AdoptedDraft[], then?: () => void) =>
      void adoption(drafts).then(then, notify.error),
    /** `adopt` for a caller that shows its own failure. */
    adoptNow: (drafts: AdoptedDraft[]) => adoption(drafts),
  };
}

export type PlanActions = ReturnType<typeof usePlanActions>;
