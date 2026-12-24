import { errorText } from "../../lib/error-text";
import { SearchX, X } from "lucide-react";
import { useVirtualizer } from "@tanstack/react-virtual";
import {
  Menu,
  Paper,
  EmptyState,
  Chip,
  Skeleton,
  Tooltip,
  UiButton,
} from "../../components/ui";
import { useEffect, useRef, useState } from "react";
import {
  LOCAL_TYPES,
  type FinderCourse,
  type Suggestion,
} from "../../lib/course-query";
import type { TermId } from "../../lib/model";
import type {
  FinderLevels,
  FinderRowView,
  StandingCount,
} from "../../platform/finder-query";
import { runsFor } from "../../platform/sync";
import { useSync } from "../../store/sync";
import { workspaceActions } from "../../store/workspace";
import { heldText } from "../../lib/sync-text";
import i18n, { t } from "../../i18n";
import type { Finder } from "./useFinder";
import { SIDE_HOME, usePlannerSides } from "./sides";
import { useResultCursor } from "./useResultCursor";
import { useFinderSelection } from "./useFinderSelection";
import {
  FinderResultRow,
  finderCellId,
  FinderSuggestions,
  STANDING,
  TAG,
  pillLabel,
} from "./FinderParts";

/**
 * Browser-address-bar style course search: type, pick a suggestion, conditions become
 * pills. Same kind = or, different kinds = and, "!" excludes. Clicking a timetable slot
 * toggles a time condition through the shared `finder`.
 */
export function CourseFinder({
  year,
  term,
  enabled,
  activate,
  finder,
  years = [],
  add,
  undo,
  manual,
  summary,
  openCourse,
  activeId,
  readOnly = false,
}: {
  year: number;
  term: TermId;
  enabled: boolean;
  activate: () => void;
  finder: Finder;
  /** The years of study an add can go to; the one on screen when empty. */
  years?: number[];
  /** Plans the rows in `termId`: the quarter on screen, or that quarter of
   * another year. */
  add: (rows: FinderRowView[], termId: TermId) => Promise<unknown>;
  undo: (courses: FinderCourse[]) => Promise<boolean>;
  manual?: () => void;
  /** Shows a result's syllabus details (over the timetable). */
  openCourse?: (row: FinderRowView) => void;
  /** The result whose details are open. */
  activeId?: string;
  readOnly?: boolean;
  /** What is on this quarter's timetable, e.g. "3 on timetable". */
  summary?: string;
}) {
  const [open, setOpen] = useState(false);
  // No suggestion is picked until the arrow keys pick one: Enter then
  // searches what was typed, whatever the list shows.
  const [active, setActive] = useState(-1);
  // The year an add goes to; the clashes shown are still the year on screen's.
  // Another year on screen starts from that year again.
  const [target, setTarget] = useState({ shown: year, year });
  const targetYear = target.shown === year ? target.year : year;
  const setTargetYear = (item: number) =>
    setTarget({ shown: year, year: item });
  const targetTerm = `${targetYear}${term.slice(4)}` as TermId;
  const {
    error,
    setError,
    selected,
    addPasted,
    clearSelected,
    mutating,
    lastAdded,
    placed,
    saving,
    toggle,
    chosen,
    chosenCredits,
    chosenClashes,
    addCourses,
    addSelected,
    undoLast,
  } = useFinderSelection(finder, (rows) => add(rows, targetTerm), undo);
  const resultsRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const composing = useRef(false);
  // Leaving the box closes the list a moment later, so a click can land
  // first; coming back to it, or a click on it, keeps the list open.
  const closing = useRef<ReturnType<typeof setTimeout>>(undefined);
  // A focus that is not a visit to the box opens no suggestions.
  const quiet = useRef(false);
  const sides = usePlannerSides();
  const openList = () => {
    clearTimeout(closing.current);
    setOpen(true);
  };
  const input = finder.input;

  // Search is local only. Core's planner downloads the year's catalog from
  // Isct-Data (the finder's reference run of that year); the finder re-reads
  // it when it lands. It needs no school account.
  const sync = useSync();
  const catalogRuns = runsFor(sync, ["reference"], String(year));
  const held = catalogRuns.flatMap((run) => (run.held ? [run.held] : []))[0];
  const downloading = catalogRuns.some((run) => !run.failure && !run.held);
  useEffect(() => {
    const focus = (event: KeyboardEvent) => {
      if (
        (event.metaKey || event.ctrlKey) &&
        event.key.toLowerCase() === "k" &&
        inputRef.current?.offsetParent
      ) {
        event.preventDefault();
        inputRef.current.focus();
        inputRef.current.select();
      }
    };
    addEventListener("keydown", focus);
    return () => removeEventListener("keydown", focus);
  }, []);

  const view = finder.page;
  const stored = view?.stored ?? 0;
  // Only an empty year waits on the download; a stored catalog stays usable
  // while Core renews it.
  const firstDownload = downloading && stored === 0;
  // Removed pills leave at once; committed ones show until Core answers.
  const factors = (view?.factors ?? [])
    .map((f) => ({
      ...f,
      alts: f.alts.filter((c) => finder.keys.includes(c.key)),
    }))
    .filter((f) => f.alts.length);
  // The department pills: "Other departments" turns them into exclusions,
  // so the same slot shows what the rest of the school teaches then.
  const departments = factors
    .flatMap((f) => f.alts)
    .filter((c) => c.type === "dept");
  const otherDepartments = () => {
    const flip = new Map(
      departments.map((c) => [
        c.key,
        c.exclude ? c.key.replace(/^!/, "") : `!${c.key}`,
      ]),
    );
    finder.replace((current) => current.map((key) => flip.get(key) ?? key));
  };
  const pendingPills = finder.pending.filter(
    (key) => !factors.some((f) => f.alts.some((c) => c.key === key)),
  );
  // The pills in the order shown. Left and Right move through them from the
  // start of the text, and Backspace or Delete removes the one moved to; the
  // focus stays in the text box.
  const pillKeys = factors.flatMap((f) => f.alts.map((c) => c.key));
  const [pillFocus, setPillFocus] = useState<string | null>(null);
  const focusedPill =
    pillFocus !== null && pillKeys.includes(pillFocus) ? pillFocus : null;
  const removePill = (key: string) =>
    finder.replace((current) => current.filter((item) => item !== key));
  const duplicates = view?.duplicates ?? 0;
  const showUnavailable = finder.includeIneligible;
  // The level buttons move when clicked; once Core's page reads the stored
  // setting, the page says which levels the list keeps to.
  const [clickedLevels, setClickedLevels] = useState<FinderLevels | null>(null);
  if (clickedLevels !== null && view?.levels === clickedLevels)
    setClickedLevels(null);
  const levels = clickedLevels ?? view?.levels ?? "all";
  const chooseLevels = (chosen: string[]) => {
    // One of the two stays chosen: both is every level.
    if (!chosen.length) return;
    const next: FinderLevels =
      chosen.length > 1 ? "all" : (chosen[0] as FinderLevels);
    setClickedLevels(next);
    workspaceActions
      .setSettings({ finderLevels: next === "all" ? null : next })
      .catch((reason: unknown) => {
        setClickedLevels(null);
        setError(errorText(reason));
      });
  };
  const live = view?.live ?? "";
  const rows = finder.rows;
  const total = view?.total ?? 0;
  const virtualRows = useVirtualizer({
    count: rows.length,
    getScrollElement: () => resultsRef.current,
    estimateSize: () => 96,
    getItemKey: (index) => rows[index].course.id,
    overscan: 5,
    // React Activity may reveal the list during a lifecycle commit.
    useFlushSync: false,
  });
  const standingOf = (row: FinderRowView) =>
    view?.standings.find((item) => item.standing === row.standing);
  const groupHeading = (group: StandingCount) => (
    <div className="finderGroup">
      {t(STANDING[group.standing])} <small>{group.count}</small>
    </div>
  );
  // Once the list is scrolled, the group of its first visible row keeps its
  // heading over the rows; the list re-renders when that row changes. A
  // heading inside one virtual row could stick only within that row, and
  // slid down over the row under it.
  const topRow = virtualRows.scrollOffset
    ? rows[virtualRows.range?.startIndex ?? -1]
    : undefined;
  const pinned = topRow && standingOf(topRow);
  // IntersectionObserver follows the scroll container. A button exposes the
  // same action to keyboard users.
  const sentinel = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!sentinel.current || typeof IntersectionObserver === "undefined")
      return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) finder.loadMore();
      },
      { root: resultsRef.current, rootMargin: "240px" },
    );
    observer.observe(sentinel.current);
    return () => observer.disconnect();
  }, [rows.length, total]); // eslint-disable-line react-hooks/exhaustive-deps
  const conditionsKey = JSON.stringify([
    year,
    term,
    finder.keys,
    showUnavailable,
    view?.levels,
  ]);
  useEffect(() => {
    resultsRef.current?.scrollTo?.({ top: 0 });
  }, [conditionsKey]);
  const cursor = useResultCursor({
    rows,
    list: resultsRef,
    virtualRows,
    search: conditionsKey,
    loadMore: finder.loadMore,
    toTimetable: sides?.toTimetable,
  });
  const at = cursor.at;
  const enterList = () => {
    setPillFocus(null);
    setActive(-1);
    setOpen(false);
    cursor.enter();
  };
  const availableSuggestions = view?.suggestions ?? [];
  const suggestions: Suggestion[] = open ? availableSuggestions : [];
  const commit = (key: string) => {
    finder.commit(key);
    setActive(-1);
    setOpen(false);
  };
  const apply = (s: Suggestion | undefined) => {
    if (!s) return;
    if (s.kind === "category") {
      finder.type(s.key);
      setActive(-1);
      setOpen(true);
      inputRef.current?.focus();
    } else if (s.kind === "course")
      toggle(s.row); // keep the text: several matches can be picked in a row
    else commit(s.key);
  };
  // Tab completes the word to the condition it names, never to a course.
  const completion = suggestions.find(
    (s) => s.kind === "category" || s.kind === "condition",
  );

  /** Left, Right, Backspace and Delete on the pills; true when handled. */
  const onPillKey = (event: React.KeyboardEvent<HTMLInputElement>) => {
    const at = focusedPill === null ? -1 : pillKeys.indexOf(focusedPill);
    const field = event.currentTarget;
    const textStart = field.selectionStart === 0 && field.selectionEnd === 0;
    if (event.key === "ArrowLeft" && at === 0) {
      // Left from the first pill goes on to the timetable side.
      sides?.toTimetable();
    } else if (
      event.key === "ArrowLeft" &&
      (at > 0 || (at < 0 && textStart && pillKeys.length))
    ) {
      setPillFocus(pillKeys[at < 0 ? pillKeys.length - 1 : at - 1] ?? null);
    } else if (at < 0) {
      // With no pill moved to, the keys are the text's.
      return false;
    } else if (event.key === "ArrowRight") {
      setPillFocus(pillKeys[at + 1] ?? null);
    } else if (event.key === "Backspace" || event.key === "Delete") {
      removePill(pillKeys[at]!);
      // Backspace goes on leftwards, Delete to the pill that moves in.
      setPillFocus(
        pillKeys[event.key === "Backspace" ? at - 1 : at + 1] ?? null,
      );
    } else {
      // Any other key leaves the pills; Escape does no more than that.
      setPillFocus(null);
      return event.key === "Escape";
    }
    return true;
  };

  const onKeyDown = (event: React.KeyboardEvent<HTMLInputElement>) => {
    // Enter or Tab that confirms a composition is the IME's, not a commit.
    if (event.nativeEvent.isComposing || event.keyCode === 229) return;
    if (cursor.onKey(event) || onPillKey(event)) {
      event.preventDefault();
    } else if ((event.metaKey || event.ctrlKey) && event.key === "Enter") {
      event.preventDefault();
      addSelected();
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const count = availableSuggestions.length;
      if (!count) return;
      // A closed list only opens, as typing opens it: the keys stay in the
      // box until the next Down goes into the list.
      if (!open) {
        setActive(-1);
        openList();
        return;
      }
      // Down stops at the last; Up from the first comes back to the box.
      setActive((i) =>
        event.key === "ArrowDown"
          ? Math.min(i + 1, count - 1)
          : Math.max(i - 1, -1),
      );
    } else if (event.key === "Enter") {
      event.preventDefault();
      if (suggestions[active]) apply(suggestions[active]);
      else if (input.trim()) commit(input.trim());
      else if (rows.length) enterList();
    } else if (event.key === "Tab" && input.trim() && open) {
      const pick = suggestions[active] ?? completion;
      if (!pick || pick.kind === "course") return;
      event.preventDefault();
      apply(pick);
    } else if (event.key === "Escape") {
      // Closing the list first, then the typed word.
      if (open && suggestions.length) setOpen(false);
      else if (input) finder.type("");
      else return;
      event.preventDefault();
      setActive(-1);
    } else if (event.key === "Backspace" && !input && pillKeys.length) {
      removePill(pillKeys[pillKeys.length - 1]!);
    } else if (event.key === "ArrowLeft" && !input && !pillKeys.length) {
      // An empty box is the search's left edge.
      if (sides?.toTimetable()) event.preventDefault();
    }
  };
  // While an IME composes, the text is shown but not searched; the
  // composition's end searches the field as it then reads, whichever order
  // the webview sends its input and composition events in.
  const onChange = (value: string, composingNow = false) => {
    activate();
    cursor.clear();
    finder.type(value, !composing.current && !composingNow);
    setActive(-1);
    setOpen(true);
  };
  const onPaste = (event: React.ClipboardEvent<HTMLInputElement>) => {
    const text = event.clipboardData.getData("text");
    event.preventDefault();
    const field = event.currentTarget;
    const pasted =
      input.slice(0, field.selectionStart ?? input.length) +
      text +
      input.slice(field.selectionEnd ?? input.length);
    activate();
    void finder
      .paste(text)
      .then((next) => {
        if (!next) return;
        if (!next.pasteHandled) {
          onChange(pasted);
          return;
        }
        addPasted(next.pasted);
        setError(
          [
            next.ineligibleCodes.length
              ? `${t("courses.notEligible")}: ${next.ineligibleCodes.join(", ")}`
              : "",
            next.missingCodes.length
              ? `${t("courses.notFound")}: ${next.missingCodes.join(", ")}`
              : "",
          ]
            .filter(Boolean)
            .join(" · "),
        );
      })
      .catch((reason) => setError(errorText(reason)));
  };

  const filteredByText = live
    ? `· ${t("courses.finder.contains")} “${live}”`
    : "";

  return (
    <Paper component="aside" className="listCard courseFinder">
      <header>
        <div className="finderTitle">
          <b>
            {term.replace("-", " ")}
            {summary && <small> · {summary}</small>}
          </b>
          {enabled && (
            <span>
              {firstDownload
                ? t("courses.downloadingTheYearCourseCatalog", { year })
                : view
                  ? t("courses.finder.catalogCount", { count: stored })
                  : t("common.loading")}
            </span>
          )}
        </div>
        <div className="courseListTools">
          {(showUnavailable || Boolean(view?.ineligible)) && (
            <UiButton
              type="button"
              aria-pressed={showUnavailable}
              onClick={() => finder.showIneligible(!showUnavailable)}
            >
              {showUnavailable
                ? t("courses.hideUnavailableCourses")
                : t("courses.showUnavailableCourses")}
            </UiButton>
          )}
          <Tooltip label={t("courses.finder.levels.hint")}>
            <span
              className="finderLevels"
              role="group"
              aria-label={t("courses.finder.levels")}
            >
              <Chip.Group
                value={levels === "all" ? ["lower", "upper"] : [levels]}
                onChange={chooseLevels}
              >
                <Chip value="lower">{t("courses.finder.levels.lower")}</Chip>
                <Chip value="upper">{t("courses.finder.levels.upper")}</Chip>
              </Chip.Group>
            </span>
          </Tooltip>
          {departments.length > 0 && (
            <UiButton
              type="button"
              aria-pressed={departments[0]!.exclude}
              onClick={otherDepartments}
            >
              {departments[0]!.exclude
                ? t("courses.finder.ownDepartment")
                : t("courses.finder.otherDepartments")}
            </UiButton>
          )}
          {manual && (
            <UiButton type="button" onClick={manual}>
              {t("courses.manual")}
            </UiButton>
          )}
        </div>
      </header>

      <div className="finderOmni">
        {/* Every click opens the list, the input already focused or not:
            after a pick it stays focused, so focus alone would not. */}
        <div
          className="finderBar"
          // The keys act on a pill or a course, not on the text.
          data-keys-away={focusedPill !== null || at !== null || undefined}
          onClick={() => {
            inputRef.current?.focus();
            setPillFocus(null);
            cursor.clear();
            setActive(-1);
            openList();
          }}
        >
          {factors.map((f) =>
            f.alts.map((c, i) => (
              <span key={c.key} className="finderPillGroup">
                {i > 0 && <span className="finderOr">/</span>}
                <button
                  type="button"
                  id={`course-finder-p${pillKeys.indexOf(c.key)}`}
                  className={`finderPill ${c.exclude ? "exclude" : c.type}`}
                  data-focused={c.key === focusedPill || undefined}
                  title={t("common.remove")}
                  onClick={(event) => {
                    event.stopPropagation();
                    removePill(c.key);
                  }}
                >
                  {c.exclude ? (
                    <b>{t("courses.not")}</b>
                  ) : TAG[c.type] ? (
                    <b>{t(TAG[c.type]!)}</b>
                  ) : null}
                  {pillLabel(c)}
                  {LOCAL_TYPES.has(c.type) && !c.exclude && (
                    <i className="finderLocal">{t("courses.finder.local")}</i>
                  )}
                  <X size={12} strokeWidth={1.75} aria-hidden />
                </button>
              </span>
            )),
          )}
          {pendingPills.map((key) => (
            <span key={key} className="finderPillGroup">
              <span className="finderPill pending" aria-busy="true">
                {key}
              </span>
            </span>
          ))}
          <input
            ref={inputRef}
            id="course-finder-input"
            value={input}
            role="combobox"
            aria-expanded={open && suggestions.length > 0}
            aria-controls="course-finder-suggestions course-finder-results"
            aria-activedescendant={
              focusedPill !== null
                ? `course-finder-p${pillKeys.indexOf(focusedPill)}`
                : at
                  ? finderCellId(rows[at.index]!.course.id, at.column)
                  : open && suggestions[active]
                    ? `course-finder-s${active}`
                    : undefined
            }
            aria-label={t("courses.findCourses")}
            title={t("courses.finder.pasteCodesHint")}
            autoComplete="off"
            spellCheck={false}
            // The pills on screen, not the keys: before the first search
            // the default keys have no pills yet and the box would be blank.
            placeholder={
              factors.length || pendingPills.length
                ? ""
                : t("courses.titleCode34Teacher")
            }
            onChange={(event) =>
              onChange(
                event.target.value,
                (event.nativeEvent as InputEvent).isComposing,
              )
            }
            onCompositionStart={() => {
              composing.current = true;
            }}
            onCompositionEnd={(event) => {
              composing.current = false;
              onChange(event.currentTarget.value);
            }}
            onKeyDown={onKeyDown}
            onPaste={onPaste}
            {...{ [SIDE_HOME]: "" }}
            onFocus={() => {
              activate();
              // Back from the timetable side, the keys are where they were.
              if (!cursor.resume() && !quiet.current) openList();
            }}
            onBlur={() => {
              setPillFocus(null);
              cursor.clear();
              closing.current = setTimeout(() => setOpen(false), 120);
            }}
          />
        </div>
        {open && suggestions.length > 0 && (
          <FinderSuggestions
            suggestions={suggestions}
            active={active}
            input={input}
            selected={selected}
            placed={placed}
            apply={apply}
          />
        )}
      </div>

      <div className="finderStatus">
        {/* Quarters the school has not published yet, by the year that
            stands in for them. */}
        {[...new Set(view?.catalogYears)]
          .filter((catalogYear) => catalogYear !== year)
          .map((catalogYear) => (
            <span key={catalogYear}>
              {t("courses.finder.borrowedCatalog", {
                year,
                catalogYear,
                quarters: view!.catalogYears
                  .flatMap((source, index) =>
                    source === catalogYear ? [`${index + 1}Q`] : [],
                  )
                  .join(" "),
              })}
            </span>
          ))}
        {/* No count until Core has searched: "0 courses" would read as an
            empty catalog. */}
        {view && (
          <span>
            {t("courses.finder.countCourses", { count: total })}{" "}
            {filteredByText}
            {duplicates > 0 && ` · ${t("courses.finder.duplicatesMerged")}`}
          </span>
        )}
        {(error || finder.error) && (
          <span className="finderError">{error || finder.error}</span>
        )}
      </div>

      <div
        className={`finderResults${finder.stale ? " stale" : ""}`}
        id="course-finder-results"
        ref={resultsRef}
        aria-busy={firstDownload || finder.stale}
        onClick={() => setOpen(false)}
        // A result's cells never hold the focus: the box keeps the keys, so
        // the arrows go on from it after a click.
        onMouseDown={(event) => {
          if (!(event.target as HTMLElement).closest(".finderRow")) return;
          event.preventDefault();
          // The mouse takes over from the arrow keys.
          cursor.clear();
          quiet.current = true;
          inputRef.current?.focus();
          quiet.current = false;
        }}
      >
        {enabled && !view && !error && <Skeleton count={6} />}
        {view && total === 0 && (
          <EmptyState icon={SearchX}>
            {firstDownload
              ? t("courses.downloadingTheYearCourseCatalog", { year })
              : stored === 0 && held
                ? heldText(held, i18n.language)
                : stored === 0
                  ? t("courses.noYearCourseCatalogIs", { year })
                  : t("courses.noMatchingCoursesRemoveA")}
          </EmptyState>
        )}
        {pinned && (
          <div className="finderPinned" aria-hidden>
            {groupHeading(pinned)}
          </div>
        )}
        <div
          style={{ height: virtualRows.getTotalSize(), position: "relative" }}
        >
          {virtualRows.getVirtualItems().map((virtualRow) => {
            const row = rows[virtualRow.index];
            const { course } = row;
            const isPlaced = placed(row);
            // Core lists the rows by how they stand; each group opens with
            // its name and count.
            const group =
              rows[virtualRow.index - 1]?.standing !== row.standing
                ? standingOf(row)
                : undefined;
            return (
              <div
                key={course.id}
                data-index={virtualRow.index}
                ref={virtualRows.measureElement}
                style={{
                  position: "absolute",
                  top: 0,
                  left: 0,
                  width: "100%",
                  transform: `translateY(${virtualRow.start}px)`,
                }}
                className={`finderRowSlot${group ? " grouped" : ""}`}
              >
                {group && groupHeading(group)}
                <FinderResultRow
                  row={row}
                  year={year}
                  live={live}
                  active={activeId === course.id}
                  selected={selected.has(course.id)}
                  placed={isPlaced}
                  saving={saving(row)}
                  disabled={readOnly}
                  busy={mutating}
                  toggle={() => toggle(row)}
                  open={() => openCourse?.(row)}
                  add={() => void addCourses([row])}
                  cursor={
                    at?.index === virtualRow.index ? at.column : undefined
                  }
                />
              </div>
            );
          })}
        </div>
        <div ref={sentinel} className="finderLoadMore">
          {rows.length < total && (
            <UiButton className="textButton" onClick={() => finder.loadMore()}>
              {t("courses.loadMoreCourses")}
            </UiButton>
          )}
        </div>
      </div>

      <footer className="finderFoot">
        {lastAdded ? (
          <span>
            {t("courses.addedCount", { count: lastAdded.length })} ·{" "}
            <button
              type="button"
              className="textButton"
              disabled={mutating}
              onClick={() => void undoLast()}
            >
              {t("common.undo")}
            </button>
          </span>
        ) : (
          <span>
            {chosen.length
              ? `${chosen.length} ${t("courses.finder.countSelected")} · ${chosenCredits} ${t("common.creditsUnit")}${chosenClashes ? ` · ${chosenClashes} ${t("courses.finder.conflicts")}` : ""}`
              : t("courses.nothingSelected")}
          </span>
        )}
        <UiButton
          type="button"
          className="button"
          disabled={!chosen.length || mutating}
          onClick={clearSelected}
        >
          {t("common.clear")}
        </UiButton>
        {years.length > 1 && (
          <Menu position="top-end">
            <Menu.Target>
              <UiButton
                type="button"
                className="button"
                title={t("courses.finder.targetYear")}
                disabled={mutating}
              >
                {t("courses.finder.addTo", { year: targetYear })}
              </UiButton>
            </Menu.Target>
            <Menu.Dropdown>
              {years.map((item) => (
                <Menu.Item
                  key={item}
                  aria-current={item === targetYear || undefined}
                  onClick={() => setTargetYear(item)}
                >
                  {item}
                  {item === year ? ` · ${term.replace("-", " ")}` : ""}
                </Menu.Item>
              ))}
            </Menu.Dropdown>
          </Menu>
        )}
        <UiButton
          type="button"
          className="button primary"
          disabled={!chosen.length || mutating}
          title={
            targetYear !== year
              ? t("courses.finder.otherYearNote", { year })
              : undefined
          }
          onClick={addSelected}
        >
          {chosen.length
            ? t("courses.addCount", { count: chosen.length })
            : t("common.add")}
        </UiButton>
      </footer>
    </Paper>
  );
}
