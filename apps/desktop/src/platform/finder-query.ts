import { t } from "../i18n";
import { getDesktopBridge } from "./desktop-bridge";

export type {
  FinderAction,
  FinderLevels,
  FinderPage,
  FinderRowView,
  StandingCount,
} from "../generated/persistence";
import type {
  YearPlan,
  YearPlanRequest,
  FinderPage,
  RequiredCourses,
  RequiredCoursesRequest,
} from "../generated/persistence";
import type { FinderRequest } from "./finder-contract";
export type { FinderRequest } from "./finder-contract";

function native() {
  const bridge = getDesktopBridge();
  if (!bridge) throw new Error(t("finderQuery.courseSearchRequiresTheNative"));
  return bridge;
}

export const finderQuery = async (
  request: FinderRequest,
): Promise<FinderPage> => native().finderQuery(request);

export const requiredCourses = async (
  request: RequiredCoursesRequest,
): Promise<RequiredCourses> => native().requiredCourses(request);

export const yearPlan = async (request: YearPlanRequest): Promise<YearPlan> =>
  native().yearPlan(request);
