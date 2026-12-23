import { create } from "zustand";
import type { PlanEdit, PlanHistoryState } from "../generated/persistence";
import type { WorkspaceIntent } from "../lib/workspace-intents";
import { notify } from "../components/notifications/notify";
import { getDesktopBridge } from "../platform/desktop-bridge";

type Mutate = (intent: WorkspaceIntent) => Promise<unknown>;

/** What Core's plan history would undo and redo, as last read. */
const usePlanHistoryStore = create<PlanHistoryState>(() => ({
  undo: null,
  redo: null,
}));

export const usePlanHistory = () => usePlanHistoryStore();

/** Reads Core's plan history again; every plan edit, Undo and Redo ends here. */
export async function refreshPlanHistory(): Promise<PlanHistoryState> {
  const bridge = getDesktopBridge();
  const state = bridge
    ? await bridge.planHistory()
    : { undo: null, redo: null };
  usePlanHistoryStore.setState(state);
  return state;
}

/** Changes the draft plan as one step. With a `message`, the notice offers to
 * undo exactly that step. Answers the step, for an Undo of its own. */
export async function editPlan(
  mutate: Mutate,
  edit: PlanEdit,
  message?: string,
): Promise<number | null> {
  await mutate({ kind: "editPlan", edit });
  const { undo } = await refreshPlanHistory();
  if (message && undo !== null)
    notify.undoable(message, () => void stepPlan(mutate, true, undo));
  return undo;
}

/** Undo (`back`) or Redo of the plan's last step, or of `step` only. */
export async function stepPlan(
  mutate: Mutate,
  back: boolean,
  step: number | null = null,
): Promise<void> {
  try {
    await mutate({ kind: back ? "undoPlanEdit" : "redoPlanEdit", step });
  } catch (error) {
    notify.error(error);
  } finally {
    await refreshPlanHistory();
  }
}
