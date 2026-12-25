import { errorText } from "../../lib/error-text";
import { useState } from "react";
import type { FinderCourse } from "../../lib/course-query";
import type { FinderRowView } from "../../platform/finder-query";
import type { Finder } from "./useFinder";

/** Core's standing says a row is never added: its subject passed, planned
 * already or awaiting its grade, or not one this study profile may take. */
export const unavailable = (row: FinderRowView) =>
  row.standing !== "open" &&
  row.standing !== "clash" &&
  row.standing !== "placed";

/** The row's subject is on the record or plan already. */
export const taken = (row: FinderRowView) =>
  row.standing === "passed" ||
  row.standing === "planned" ||
  row.standing === "awaiting";

/** An add the row shows before Core confirms it. `after` is the last
 * request sent when it settled; a page sent later is authoritative. */
type Mark = { placed: boolean; saving: boolean; after: number };

export type FinderSelection = ReturnType<typeof useFinderSelection>;

export function useFinderSelection(
  finder: Finder,
  add: (rows: FinderRowView[]) => Promise<unknown>,
) {
  const [error, setError] = useState("");
  const [selected, setSelected] = useState<Map<string, FinderRowView>>(
    () => new Map(),
  );
  const [marks, setMarks] = useState<Map<string, Mark>>(() => new Map());
  const [mutating, setMutating] = useState(false);
  const placed = (row: FinderRowView) => {
    const mark = marks.get(row.course.id);
    return mark && finder.shown <= mark.after ? mark.placed : row.placed;
  };
  const saving = (row: FinderRowView) =>
    Boolean(marks.get(row.course.id)?.saving);

  // A pick reads as the finder has it now (credits and clashes follow the
  // timetable); one that has left the results reads as it was picked.
  const chosen = [...selected.values()]
    .map(
      (row) =>
        finder.rows.find((current) => current.course.id === row.course.id) ??
        row,
    )
    .filter((row) => !unavailable(row) && !placed(row));
  const chosenCredits = chosen.reduce((sum, row) => sum + row.credits, 0);
  const chosenClashes = chosen.filter((row) => row.standing === "clash").length;
  const toggle = (row: FinderRowView) => {
    if (placed(row) || unavailable(row)) return;
    setSelected((current) => {
      const next = new Map(current);
      if (next.has(row.course.id)) next.delete(row.course.id);
      else next.set(row.course.id, row);
      return next;
    });
  };
  const mark = (courses: FinderCourse[], next: Mark | undefined) =>
    setMarks((current) => {
      const marked = new Map(current);
      for (const course of courses)
        if (next) marked.set(course.id, next);
        else marked.delete(course.id);
      return marked;
    });
  // The rows say "Added" at once; a failed write puts them back.
  const addCourses = async (rows: FinderRowView[]) => {
    if (mutating) return;
    const courses = rows.map((row) => row.course);
    setMutating(true);
    setError("");
    mark(courses, { placed: true, saving: true, after: Infinity });
    try {
      await add(rows);
      mark(courses, { placed: true, saving: false, after: finder.issued() });
      setSelected((current) => {
        const next = new Map(current);
        courses.forEach((course) => next.delete(course.id));
        return next;
      });
    } catch (reason) {
      mark(courses, undefined);
      setError(errorText(reason));
    } finally {
      setMutating(false);
    }
  };
  const addSelected = () => {
    if (!chosen.length) return;
    void addCourses(chosen);
  };

  const addPasted = (rows: FinderRowView[]) =>
    setSelected((current) => {
      const selection = new Map(current);
      for (const row of rows) selection.set(row.course.id, row);
      return selection;
    });

  const clearSelected = () => setSelected(new Map());

  return {
    error,
    setError,
    selected,
    addPasted,
    clearSelected,
    mutating,
    placed,
    saving,
    toggle,
    chosen,
    chosenCredits,
    chosenClashes,
    addCourses,
    addSelected,
  };
}
