import { Button, ErrorBanner, Tag, UiButton } from "../../components/ui";
import { t } from "../../i18n";
import type {
  ClashGroup,
  ClashMember,
  PlanMove,
} from "../../generated/persistence";
import { classLabel, DAYS } from "../../lib/course-query";
import type { TermId } from "../../lib/model";
import { ClassMenu, MoveDraft, PlanningPanel } from "./CoursePanel";
import { useYearPlan, type ClashChoice } from "./usePlan";

function Member({
  member,
  move,
  busy,
  readOnly,
  open,
  choose,
}: {
  member: ClashMember;
  move?: PlanMove;
  busy: boolean;
  readOnly: boolean;
  open?: () => void;
  choose: (choice: ClashChoice) => void;
}) {
  const { courseId, draftTerm, title } = member;
  const draft = courseId && draftTerm ? { courseId, draftTerm, title } : null;
  return (
    <li>
      <div className="clashMember">
        {open ? (
          <UiButton type="button" className="textButton" onClick={open}>
            {member.title}
          </UiButton>
        ) : (
          <b>{member.title}</b>
        )}
        <small>{member.code}</small>
        {member.recommended?.mark === "required" && (
          <Tag tone="warn">{t("courses.required.mark")}</Tag>
        )}
      </div>
      {member.courseId && !member.draftTerm && (
        <small>{t("courses.clashGroups.fixed")}</small>
      )}
      {!readOnly && draft && (
        <div className="clashActions">
          <ClassMenu
            classes={member.classes}
            busy={busy}
            run={(course) =>
              choose({
                kind: "class",
                ...draft,
                offeringId: course.id,
                to: classLabel(course),
              })
            }
          />
          {move && (
            <MoveDraft
              move={move}
              busy={busy}
              run={(to) => choose({ kind: "move", ...draft, move, to })}
            />
          )}
          <Button
            size="xs"
            variant="light"
            color="red"
            disabled={busy}
            onClick={() => choose({ kind: "remove", ...draft })}
          >
            {t("common.remove")}
          </Button>
        </div>
      )}
    </li>
  );
}

const titleOf = (group: ClashGroup, courseId: string) =>
  group.members.find((member) => member.courseId === courseId)?.title ?? "";

/** Every clash of the year on screen, each with its ways out. */
export function ClashPanel({
  term,
  readOnly,
  busy,
  close,
  openCourse,
  choose,
}: {
  term: TermId;
  readOnly: boolean;
  /** A choice is being saved. */
  busy: boolean;
  close: () => void;
  openCourse: (courseId: string) => void;
  choose: (choice: ClashChoice) => void;
}) {
  const query = useYearPlan(term);
  const groups = query.value?.groups;
  const moves = query.value?.moves;
  return (
    <PlanningPanel
      title={t("courses.clashGroups.title", { year: term.slice(0, 4) })}
      subtitle={
        groups ? t("courses.clashGroups.count", { count: groups.length }) : ""
      }
      close={close}
    >
      {query.error && (
        <ErrorBanner onRetry={query.retry}>{query.error}</ErrorBanner>
      )}
      {groups && !groups.length && <p>{t("courses.clashGroups.none")}</p>}
      {groups?.map((group) => {
        const onScreen = group.slots.some((slot) => slot.termId === term);
        return (
          <section
            key={`${group.slots[0]!.termId}:${group.members.map((member) => member.courseId ?? member.title).join(":")}`}
            className="clashGroup"
          >
            <div className="clashSlots">
              {group.slots.map((slot) => (
                <Tag
                  key={`${slot.termId}-${slot.day}-${slot.startTime}`}
                  tone="danger"
                >
                  {slot.termId.slice(5)} {DAYS[slot.day - 1]} {slot.startTime}–
                  {slot.endTime}
                </Tag>
              ))}
            </div>
            {group.inseparable.map(([first, second]) => (
              <p key={`${first}:${second}`} className="clashInseparable">
                {t("courses.clashGroups.inseparable", {
                  first: titleOf(group, first),
                  second: titleOf(group, second),
                })}
              </p>
            ))}
            <ul>
              {group.members.map((member) => (
                <Member
                  key={member.courseId ?? member.title}
                  member={member}
                  move={member.courseId ? moves?.[member.courseId] : undefined}
                  busy={busy}
                  readOnly={readOnly}
                  open={
                    onScreen && member.courseId
                      ? () => openCourse(member.courseId!)
                      : undefined
                  }
                  choose={choose}
                />
              ))}
            </ul>
          </section>
        );
      })}
    </PlanningPanel>
  );
}
