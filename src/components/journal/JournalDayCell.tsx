import * as React from "react";

import { format } from "date-fns";
import { FlagIcon, MedalIcon } from "lucide-react";
import Link from "next/link";

import { PreviewCard as PreviewCardPrimitive } from "@base-ui/react/preview-card";
import type { PlannedTraining } from "@server/db/types";

import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "~/components/ui/popover";
import { getActiveDateLocale } from "~/i18n/activeDateLocale";
import { sportTypeLabel } from "~/i18n/labels";
import { useT } from "~/i18n/useT";
import { cn } from "~/lib/utils";
import { formatCompactDuration } from "~/utils/format";
import { getSportConfig, workoutKind } from "~/utils/sportConfig";

import { useMapPrefetch } from "./ActivityPreviewCard";
import { PlannedTrainingChip } from "./PlannedTrainingChip";
import { useJournalPlanner } from "./journalPlanner";
import { useJournalPreviewHandles } from "./journalPreview";
import { useJournalActivityHref } from "./journalView";
import type { JournalActivity, JournalDay } from "./useJournalWeeks";

/** Chips (planned + activities) shown before collapsing the rest into a "+N more" badge. */
const MAX_VISIBLE_ITEMS = 3;

/**
 * Map of `stravaId → all-time record labels` for the loaded athlete, provided by
 * the Journal so chips can badge PRs without prop-drilling through the memoized
 * week rows. Empty by default (no records / still loading).
 */
export const JournalRecordsContext = React.createContext<Map<number, string[]>>(
  new Map(),
);

/** Discrete training-load zone a day falls into, relative to a busy day. */
export type LoadTier = "none" | "easy" | "moderate" | "hard";

/** Left-edge stripe colour per load zone (shared with the legend). */
export const TIER_STYLE: Record<Exclude<LoadTier, "none">, { bar: string }> = {
  easy: { bar: "bg-chart-5" },
  moderate: { bar: "bg-chart-8" },
  hard: { bar: "bg-chart-1" },
};

/**
 * Bucket a day's load into a zone relative to the athlete's own busy day
 * (`scale` ≈ their 90th-percentile day): up to half of that is easy, up to a
 * full busy day is moderate, beyond it is hard.
 */
export function getLoadTier(totalLoad: number, scale: number): LoadTier {
  if (totalLoad <= 0) {
    return "none";
  }
  if (scale <= 0) {
    return "easy";
  }
  const ratio = totalLoad / scale;
  if (ratio <= 0.5) {
    return "easy";
  }
  if (ratio <= 1) {
    return "moderate";
  }
  return "hard";
}

/**
 * A completed activity as a sport-tinted link (race ring, PR medal) that opens
 * the Journal's shared preview card (one popup for all of them) with this
 * activity as the payload, and warms its route map on hover. Shared by the
 * month view's chips and the week view's positioned blocks.
 */
export function ActivityBlock({
  activity,
  className,
  backdrop = "transparent",
  compact,
  href: hrefProp,
  variant = "chip",
}: {
  activity: JournalActivity;
  href?: string;
  variant?: "chip" | "card";
  /** Sizing / transition classes for where the block sits. */
  className?: string;
  /** What the sport tint is mixed over (opaque in the week time-grid). */
  backdrop?: string;
  /** Hide the stats line when too short to fit a second row. */
  compact?: boolean;
}) {
  const t = useT();
  const config = getSportConfig(activity.type);
  const Icon = config.icon;
  const stats = config.formatJournalStats(activity);

  const records = React.useContext(JournalRecordsContext);
  const activityRecords = records.get(activity.stravaId);
  const isRace = workoutKind(activity.workoutType) === "race";
  const isPr = activityRecords != null && activityRecords.length > 0;
  const journalHref = useJournalActivityHref(
    activity.startDateLocal,
    activity.stravaId,
  );

  const handles = useJournalPreviewHandles();
  const prefetch = useMapPrefetch(activity.stravaId);

  return (
    <PreviewCardPrimitive.Trigger
      handle={handles.activity}
      payload={{ activity, records: activityRecords }}
      onPointerEnter={prefetch.onPointerEnter}
      onPointerLeave={prefetch.onPointerLeave}
      render={
        <Link
          href={hrefProp ?? journalHref}
          aria-label={
            isRace
              ? t("journal.activity.race", { name: activity.name })
              : activity.name
          }
          className={cn(
            "flex min-w-0 flex-col gap-0.5 overflow-hidden rounded px-1 py-0.5 leading-tight hover:brightness-95 @max-[5rem]/slot:items-center @max-[5rem]/slot:px-0 dark:hover:brightness-110",
            variant === "card" && "gap-1 rounded-md p-3",
            className,
            // Races get a gold ring so they stand out from training days.
            isRace && "ring-1 ring-amber-400/80 ring-inset",
          )}
          style={{
            backgroundColor: `color-mix(in oklab, ${config.color} 16%, ${backdrop})`,
          }}
        >
          <span className="flex min-w-0 items-center gap-1">
            <Icon className="size-3 shrink-0" style={{ color: config.color }} />
            <span
              className={cn(
                "text-foreground truncate font-medium @max-[5rem]/slot:hidden",
                variant === "card" ? "text-sm" : "text-xs",
              )}
            >
              {activity.name || sportTypeLabel(activity.type, t)}
            </span>
            {isRace && (
              <FlagIcon
                className="size-3 shrink-0 text-amber-500 @max-[3rem]/slot:sr-only"
                aria-label={t("journal.raceBadge")}
              />
            )}
            {isPr && (
              <MedalIcon
                className="size-3 shrink-0 text-amber-500 @max-[3rem]/slot:sr-only"
                aria-label={t("journal.personalRecord", {
                  records: activityRecords?.join(", ") ?? "",
                })}
              />
            )}
          </span>
          {!compact && (
            <span className="hidden text-[11px] leading-none tabular-nums @max-[2.25rem]/slot:text-[10px] @min-[1.875rem]/slot:@max-[5rem]/slot:block">
              {formatCompactDuration(activity.movingTime)}
            </span>
          )}
          {stats && !compact && (
            <span
              className={cn(
                "text-muted-foreground truncate tabular-nums @max-[5rem]/slot:hidden",
                variant === "card" ? "text-xs" : "text-[11px]",
              )}
            >
              {stats}
            </span>
          )}
        </Link>
      }
    />
  );
}

/** A single entry in a day cell: a still-planned training or a done activity. */
type DayItem =
  | { kind: "planned"; planned: PlannedTraining }
  | { kind: "activity"; activity: JournalActivity };

/** Render a day item to its chip, keyed within the combined planned+activity list. */
function renderDayItem(item: DayItem) {
  return item.kind === "planned" ? (
    <PlannedTrainingChip
      key={`planned-${item.planned.id}`}
      training={item.planned}
    />
  ) : (
    <ActivityBlock
      key={`activity-${item.activity.stravaId}`}
      activity={item.activity}
      className="transition-colors"
    />
  );
}

export function JournalDayCell({
  day,
  dayLoadScale,
}: {
  day: JournalDay;
  dayLoadScale: number;
}) {
  const t = useT();
  const planner = useJournalPlanner();

  // Planned trainings and activities share one fold: plans first (the day's
  // to-do list), then activities (already sorted heaviest-load first). A shared
  // budget keeps a day packed with plans from overflowing the fixed-height cell,
  // and lists both kinds in the "+N more" popover.
  const items: DayItem[] = [
    ...day.plannedTrainings.map((planned): DayItem => ({
      kind: "planned",
      planned,
    })),
    ...day.activities.map((activity): DayItem => ({
      kind: "activity",
      activity,
    })),
  ];
  const visible = items.slice(0, MAX_VISIBLE_ITEMS);
  const hiddenCount = items.length - visible.length;

  // Encode the day's load as a discrete zone shown on the cell's left edge, so
  // the calendar reads as a training-intensity map without ambiguity.
  const tier = getLoadTier(day.totalLoad, dayLoadScale);

  return (
    <div
      role="gridcell"
      aria-current={day.isToday ? "date" : undefined}
      // Double-click an empty part of the cell to plan a training on this day.
      onDoubleClick={() => planner?.onCreatePlanned(day.date)}
      className="border-border relative flex min-w-0 cursor-default flex-col gap-0.5 overflow-hidden border-l p-1 first:border-l-0 @max-3xl/month:p-0.5"
    >
      {tier !== "none" && (
        <span
          aria-hidden
          title={t("journal.tierLoad", {
            tier: t(`journal.tier.${tier}`),
            load: Math.round(day.totalLoad),
          })}
          className={cn(
            "absolute top-0 bottom-0 left-0 w-0.75",
            TIER_STYLE[tier].bar,
          )}
        />
      )}
      {/* Fixed-height, centered row so today's pill doesn't grow the header and
          push this cell's chips out of alignment with the rest of the week. */}
      <div className="flex h-5 shrink-0 items-center @max-3xl/month:justify-center">
        <span
          aria-label={format(day.date, "EEEE d MMMM", {
            locale: getActiveDateLocale(),
          })}
          className={cn(
            "text-muted-foreground px-1 text-[11px] leading-none font-medium",
            day.isToday &&
              "bg-primary text-primary-foreground rounded-full px-1.5 py-0.5",
          )}
        >
          {format(day.date, "d")}
        </span>
      </div>

      <div
        className={cn(
          "@container/slot flex min-h-0 flex-col gap-0.5",
          visible.length < MAX_VISIBLE_ITEMS
            ? "@max-3xl/month:*:min-h-10 @max-3xl/month:*:justify-center"
            : "*:py-0 @max-3xl/month:*:gap-0 @max-3xl/month:*:leading-none",
        )}
        // Double-clicking existing content shouldn't also open the planner.
        onDoubleClick={(e) => e.stopPropagation()}
      >
        {visible.map(renderDayItem)}
        {hiddenCount > 0 && (
          <Popover>
            <PopoverTrigger
              aria-label={t("journal.moreActivities", { count: hiddenCount })}
              className="text-muted-foreground hover:text-foreground h-4 w-fit shrink-0 cursor-pointer px-1 text-[11px] leading-none underline-offset-2 transition-colors hover:underline @max-[5rem]/slot:self-center"
            >
              <span className="@max-[5rem]/slot:hidden">
                {t("journal.moreActivities", { count: hiddenCount })}
              </span>
              <span className="hidden @max-[5rem]/slot:inline">
                +{hiddenCount}
              </span>
            </PopoverTrigger>
            <PopoverContent align="start" className="w-60 gap-2 p-2">
              <div className="text-muted-foreground px-1 text-xs font-medium">
                {format(day.date, "EEEE d MMMM", {
                  locale: getActiveDateLocale(),
                })}
              </div>
              <div className="flex flex-col gap-0.5">
                {items.map(renderDayItem)}
              </div>
            </PopoverContent>
          </Popover>
        )}
      </div>
    </div>
  );
}
