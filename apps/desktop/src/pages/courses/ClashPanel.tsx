import { Button, ErrorBanner, Menu, Tag, UiButton } from "../../components/ui";
import { t } from "../../i18n";
import type {
  ClashGroup,
  ClashGroups,
  ClashMember,
  PlanMove,
} from "../../generated/persistence";
import { classLabel, clashText, DAYS } from "../../lib/course-query";
import type { TermId } from "../../lib/model";
import { clashGroups } from "../../platform/finder-query";
import { useViewQuery } from "../../platform/view-query";
import { MoveDraft, PlanningPanel } from "./CoursePanel";

/** What the panel asks for: another class or another year, or no plan. */
export type ClashChoice =
  | { kind: "class"; member: ClashMember; offeringId: string; to: string }
  | { kind: "move"; member: ClashMember; move: PlanMove; to: string }
  | { kind: "remove"; member: ClashMember };

/** The year's clashes and where each draft of it moves, one read for the
 * clash list and the course panel. */
export function useYearClashes(term: TermId, enabled = true) {
  return useViewQuery<ClashGroups>(
    ["clashGroups", term],
    async () => {
      const value = await clashGroups({ term });
      return { value, reads: value.reads, seq: value.seq };
    },
    enabled,
  );
}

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
      {!readOnly && member.draftTerm && (
        <div className="clashActions">
          {member.classes.length > 0 && (
            <Menu position="bottom-start">
              <Menu.Target>
                <Button size="xs" variant="light" disabled={busy}>
                  {t("courses.clashGroups.changeClass")}
                </Button>
              </Menu.Target>
              <Menu.Dropdown>
                {member.classes.map(({ course, clashes }) => (
                  <Menu.Item
                    key={course.id}
                    onClick={() =>
                      choose({
                        kind: "class",
                        member,
                        offeringId: course.id,
                        to: classLabel(course),
                      })
                    }
                  >
                    {[
                      classLabel(course),
                      clashText(clashes) || t("courses.clashGroups.noClash"),
                    ].join(" · ")}
                  </Menu.Item>
                ))}
              </Menu.Dropdown>
            </Menu>
          )}
          {move && (
            <MoveDraft
              move={move}
              busy={busy}
              run={(to) => choose({ kind: "move", member, move, to })}
            />
          )}
          <Button
            size="xs"
            variant="light"
            color="red"
            disabled={busy}
            onClick={() => choose({ kind: "remove", member })}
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
  const query = useYearClashes(term);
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
