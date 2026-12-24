import type { TrialDraft } from "../generated/persistence";
import { t, type MessageKey } from "../i18n";

const CHECK_TEXT: Record<TrialDraft["check"]["kind"], MessageKey> = {
  unpublished: "courses.plannedFromSyllabus",
  matches: "courses.trial.matches",
  changed: "courses.trial.changed",
  classGone: "courses.trial.classGone",
  notOffered: "courses.trial.notOffered",
};

/** Whether the year's own syllabus disagrees with a trial draft, so the
 * person has to change it (Core's `TrialCheck`). */
export const trialMismatch = (trial: TrialDraft) =>
  trial.check.kind === "changed" ||
  trial.check.kind === "classGone" ||
  trial.check.kind === "notOffered";

/** How a trial draft stands, in one sentence: the year it was planned from
 * while its quarter's syllabus is not out, else how it compares. */
export const trialText = (trial: TrialDraft) =>
  t(CHECK_TEXT[trial.check.kind], {
    year:
      trial.check.kind === "unpublished"
        ? trial.sourceYear
        : trial.termId.slice(0, 4),
  });
