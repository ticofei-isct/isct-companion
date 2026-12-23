import { errorText } from "../../lib/error-text";
import { SearchX, Check, ChevronRight, X } from "lucide-react";
import { useVirtualizer } from "@tanstack/react-virtual";
import {
  Checkbox,
  Menu,
  Paper,
  EmptyState,
  Skeleton,
} from "../../components/ui";
import { useEffect, useRef, useState } from "react";

import { UiButton } from "../../components/ui";
import {
  LOCAL_TYPES,
  clashText,
  scheduleText,
  type Condition,
  type FinderCourse,
  type Suggestion,
} from "../../lib/course-query";
import type { TermId } from "../../lib/model";
import { creditText } from "../../lib/academic";
import type { FinderRowView } from "../../platform/finder-query";
import type {
  CourseEligibility,
  RowStanding,
} from "../../generated/persistence";
import { runsFor } from "../../platform/sync";
import { useSync } from "../../store/sync";
import { heldText } from "../../lib/sync-text";
import i18n, { t, type MessageKey } from "../../i18n";
import type { Finder } from "./useFinder";
import { unavailable, useFinderSelection } from "./useFinderSelection";

/** Core names the official filter groups in English; this table gives each
 * name its catalog key and leaves any other name as Core wrote it. */
const GROUP_NAMES: Record<string, MessageKey> = {
  "Course level": "courses.finder.group.level",
  Quarter: "common.quarter",
  "Day / delivery": "courses.finder.group.delivery",
  "Starting period": "courses.finder.group.start",
  "Course category": "courses.finder.group.category",
  "Requirement category": "courses.finder.group.requirement",
  "Teaching language": "courses.finder.group.language",
  "Official recommendations": "courses.finder.group.recommended",
  "Other official filters": "courses.finder.group.other",
};
const groupName = (name: string) =>
  GROUP_NAMES[name] ? t(GROUP_NAMES[name]) : name;

const TAG: Partial<Record<Condition["type"], MessageKey>> = {
  quarter: "common.quarter",
  time: "courses.time",
  code: "courses.code",
  dept: "settings.main.department",
  level: "courses.level",
  format: "courses.format",
  lang: "common.language",
  kind: "courses.type",
  credits: "courses.credits",
};

function Highlight({ text, query }: { text: string; query: string }) {
  const index = query ? text.toLowerCase().indexOf(query.toLowerCase()) : -1;
  if (index < 0) return <>{text}</>;
  return (
    <>
      {text.slice(0, index)}
      <mark>{text.slice(index, index + query.length)}</mark>
      {text.slice(index + query.length)}
    </>
  );
}

function eligibilityLabel(eligibility: CourseEligibility | undefined) {
  switch (eligibility?.reason) {
    case "undergraduateFirstYearUpperLevel":
      return t("courses.notAvailableToRegularFirst");
    case "masterFirstSemesterHumanitiesUpperLevel":
      return t("courses.availableToMastersStudentsFrom");
    case "graduateCourseApprovalRequired":
      return t("courses.courseApprovalAfterTheResearch");
    case "leadershipWorkshopGradeRequired":
      return t("courses.aLeadershipWorkshopGradeOf");
    case "doctoralFirstSemesterGenerallyRestricted":
      return t("courses.generallyUnavailableDuringTheFirst");
    case "doctoralFirstSemesterRestricted":
      return t("courses.notAvailableDuringTheFirst");
    case "separateApplicationRequired":
      return t("courses.aSeparateCourseApplicationMust");
    case "ruleYearUnsupported":
      return t("courses.thisRuleIsNotYet");
    default:
      return undefined;
  }
}
const unavailableLabel = (row: FinderRowView) =>
  row.standing === "passed"
    ? t("courses.finder.passedHint")
    : (eligibilityLabel(row.eligibility) ??
      t("courses.notAvailableForThisStudy"));
const STANDING: Record<RowStanding, MessageKey> = {
  open: "courses.finder.standing.open",
  clash: "courses.finder.standing.clash",
  placed: "courses.finder.standing.placed",
  passed: "courses.finder.standing.passed",
  ineligible: "courses.finder.standing.ineligible",
};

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
  undo: (courses: FinderCourse[]) => Promise<unknown>;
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
  const [targetYear, setTargetYear] = useState(year);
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
  const duplicates = view?.duplicates ?? 0;
  const showUnavailable = finder.includeIneligible;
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
  ]);
  useEffect(() => {
    resultsRef.current?.scrollTo?.({ top: 0 });
  }, [conditionsKey]);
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

  const onKeyDown = (event: React.KeyboardEvent<HTMLInputElement>) => {
    // Enter or Tab that confirms a composition is the IME's, not a commit.
    if (event.nativeEvent.isComposing || event.keyCode === 229) return;
    if ((event.metaKey || event.ctrlKey) && event.key === "Enter") {
      event.preventDefault();
      addSelected();
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const count = availableSuggestions.length;
      if (!count) return;
      setOpen(true);
      // From nothing picked, Down picks the first and Up the last.
      setActive((i) =>
        !open || i < 0
          ? event.key === "ArrowDown"
            ? 0
            : count - 1
          : (i + (event.key === "ArrowDown" ? 1 : -1) + count) % count,
      );
    } else if (event.key === "Enter") {
      event.preventDefault();
      if (suggestions[active]) apply(suggestions[active]);
      else if (input.trim()) commit(input.trim());
      else if (chosen.length) addSelected();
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
    } else if (event.key === "Backspace" && !input && finder.keys.length) {
      finder.replace((current) => current.slice(0, -1));
    }
  };
  // While an IME composes, the text is shown but not searched; the
  // composition's end searches the field as it then reads, whichever order
  // the webview sends its input and composition events in.
  const onChange = (value: string, composingNow = false) => {
    activate();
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

  const pillLabel = (c: Condition) =>
    c.type === "code" ||
    c.type === "time" ||
    c.type === "level" ||
    c.type === "dept" ||
    c.type === "quarter"
      ? c.label
      : groupName(c.label);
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
        <div className="finderBar" onClick={() => inputRef.current?.focus()}>
          {factors.map((f) =>
            f.alts.map((c, i) => (
              <span key={c.key} className="finderPillGroup">
                {i > 0 && <span className="finderOr">/</span>}
                <button
                  type="button"
                  className={`finderPill ${c.exclude ? "exclude" : c.type}`}
                  title={t("common.remove")}
                  onClick={(event) => {
                    event.stopPropagation();
                    finder.replace((current) =>
                      current.filter((key) => key !== c.key),
                    );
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
            aria-controls="course-finder-suggestions"
            aria-activedescendant={
              open && suggestions[active]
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
            onFocus={() => {
              activate();
              setOpen(true);
            }}
            onBlur={() => setTimeout(() => setOpen(false), 120)}
          />
        </div>
        {open && suggestions.length > 0 && (
          <div
            className="finderSuggestions"
            id="course-finder-suggestions"
            role="listbox"
            onMouseDown={(event) => event.preventDefault()}
          >
            {suggestions.map((s, i) => {
              const head = {
                category: t("courses.filterCategories"),
                condition: input.trim()
                  ? t("courses.conditions")
                  : t("courses.common"),
                course: t("common.courses"),
                text: t("courses.search"),
              }[s.kind];
              const prev = suggestions[i - 1];
              const showHead = !prev || prev.kind !== s.kind;
              const query = input.replace(/^!/, "").trim();
              return (
                <div
                  key={`${s.kind}-${s.kind === "course" ? s.row.course.id : s.key}`}
                >
                  {showHead && <div className="finderHead">{head}</div>}
                  <div
                    id={`course-finder-s${i}`}
                    role="option"
                    aria-selected={i === active}
                    className={
                      s.kind === "course" && s.outside
                        ? "finderSuggestion outside"
                        : "finderSuggestion"
                    }
                    // Pointing only highlights; Enter keeps to the keys'
                    // pick, so a resting pointer never changes what it does.
                    onClick={() => apply(s)}
                  >
                    {s.kind === "category" && (
                      <>
                        <span>{groupName(s.label)}</span>
                        <ChevronRight
                          size={12}
                          strokeWidth={1.75}
                          aria-hidden
                        />
                      </>
                    )}
                    {s.kind === "condition" && (
                      <>
                        <span>
                          {s.condition.exclude ? (
                            <b>{t("courses.not")}</b>
                          ) : TAG[s.condition.type] ? (
                            <b>{t(TAG[s.condition.type]!)}</b>
                          ) : null}
                          <Highlight
                            text={pillLabel(s.condition)}
                            query={query}
                          />
                        </span>
                        {s.count >= 0 && (
                          <small className={s.count ? "" : "zero"}>
                            {s.count}
                          </small>
                        )}
                      </>
                    )}
                    {s.kind === "course" && (
                      <>
                        <span>
                          {selected.has(s.row.course.id) && (
                            <Check
                              className="finderCheck"
                              size={12}
                              strokeWidth={1.75}
                              aria-hidden
                            />
                          )}
                          <Highlight text={s.row.course.title} query={query} />
                          <em>
                            <Highlight text={s.row.course.code} query={query} />{" "}
                            · {scheduleText(s.row.course)} ·{" "}
                            {s.row.course.quarters.join(" ")}
                          </em>
                        </span>
                        <small>
                          {placed(s.row)
                            ? t("courses.onTimetable")
                            : selected.has(s.row.course.id)
                              ? t("courses.selected")
                              : s.outside
                                ? t("courses.finder.outsideFilters")
                                : t("courses.enterToSelect")}
                        </small>
                      </>
                    )}
                    {s.kind === "text" && (
                      <>
                        <span>
                          {s.key.startsWith("!")
                            ? `${t("courses.not")} “${query}”`
                            : `${t("courses.searchFor")} “${query}”`}
                        </span>
                        {s.count >= 0 && (
                          <small className={s.count ? "" : "zero"}>
                            {s.count}
                          </small>
                        )}
                      </>
                    )}
                  </div>
                </div>
              );
            })}
            <div className="finderKeys">
              <span>
                <kbd>↑↓</kbd> {t("courses.finder.hintChoose")}
              </span>
              <span>
                <kbd>↵</kbd> {t("courses.finder.hintEnter")}
              </span>
              <span>
                <kbd>Tab</kbd> {t("courses.finder.hintComplete")}
              </span>
              <span>
                <kbd>!</kbd> {t("courses.finder.hintExclude")}
              </span>
            </div>
          </div>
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
        className="finderResults"
        ref={resultsRef}
        aria-busy={firstDownload}
        onClick={() => setOpen(false)}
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
        <div
          style={{ height: virtualRows.getTotalSize(), position: "relative" }}
        >
          {virtualRows.getVirtualItems().map((virtualRow) => {
            const row = rows[virtualRow.index];
            const { course, matched } = row;
            const isPlaced = placed(row);
            const isSaving = saving(row);
            const blocked = unavailable(row);
            const eligibilityNote = eligibilityLabel(row.eligibility);
            const eligibilityUnknown =
              row.eligibility?.status === "unknown" && Boolean(eligibilityNote);
            const rec = row.recommended;
            const clashes = isPlaced ? [] : row.clashes;
            // Core lists the rows by how they stand; each group opens with
            // its name and count.
            const group =
              rows[virtualRow.index - 1]?.standing !== row.standing
                ? view?.standings.find((item) => item.standing === row.standing)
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
                {group && (
                  <div className="finderGroup">
                    {t(STANDING[group.standing])} <small>{group.count}</small>
                  </div>
                )}
                <div
                  className={`finderRow${isPlaced ? " placed" : ""}${row.standing === "passed" ? " passed" : ""}${activeId === course.id ? " active" : ""}`}
                >
                  <Checkbox
                    id={`finder-${course.id}`}
                    aria-label={t("courses.select")}
                    checked={selected.has(course.id)}
                    disabled={isPlaced || blocked || readOnly}
                    title={blocked ? unavailableLabel(row) : undefined}
                    onCheckedChange={() => toggle(row)}
                  />
                  <button
                    type="button"
                    className="finderMain"
                    onClick={() => openCourse?.(row)}
                  >
                    <b>
                      <Highlight text={course.title} query={live} />
                    </b>
                    <small>
                      <code>{course.code}</code> · {scheduleText(course)} ·{" "}
                      {course.quarters.join(" ")}
                      {course.year !== year &&
                        ` · ${t("courses.syllabusOfYear", { year: course.year })}`}
                      {` · ${creditText(course.credits, t)}`}
                      {matched.length > 0 && <em> · {matched.join(" / ")}</em>}
                    </small>
                    <span className="finderBadges">
                      {rec && (
                        <i className="rec">
                          {rec.group}
                          {rec.mark === "required"
                            ? " ◎"
                            : rec.mark
                              ? " ○"
                              : ` ${t("syncStatus.source.kyomu")}`}
                        </i>
                      )}
                      {clashes.length > 0 && (
                        <i
                          className={
                            row.standing === "clash" ? "clash" : "eventClash"
                          }
                        >
                          {clashText(clashes)}
                        </i>
                      )}
                      {blocked && (
                        <i className="clash">{unavailableLabel(row)}</i>
                      )}
                      {eligibilityUnknown && (
                        <i className="eligibilityUnknown">{eligibilityNote}</i>
                      )}
                    </span>
                  </button>
                  {isPlaced ? (
                    <i
                      className={`finderPlaced${isSaving ? " saving" : ""}`}
                      aria-busy={isSaving}
                    >
                      {isSaving ? t("courses.addedSaving") : t("courses.added")}
                    </i>
                  ) : (
                    <UiButton
                      type="button"
                      className="finderAdd"
                      disabled={readOnly || mutating || blocked}
                      title={blocked ? unavailableLabel(row) : undefined}
                      onClick={() => void addCourses([row])}
                    >
                      {t("common.add")}
                    </UiButton>
                  )}
                </div>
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
