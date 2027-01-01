import * as React from "react";

import { cn } from "~/lib/utils";
import { formatCompactDuration } from "~/utils/format";
import { getSportConfig } from "~/utils/sportConfig";

/**
 * Sport-tinted fill + dashed border shared by every planned-training block (the
 * month chip, the week block, and the drag ghost): colourful and legible. The
 * fill is opaque (mixed over the background, not transparent) so it fully covers
 * the week view's time-grid, while the dashed outline keeps it reading as a
 * still-to-do plan — distinct from the solid completed-activity chips.
 */
export function plannedBlockStyle(color: string): React.CSSProperties {
  return {
    backgroundColor: `color-mix(in oklab, ${color} 18%, var(--background))`,
    borderColor: `color-mix(in oklab, ${color} 60%, transparent)`,
  };
}

/**
 * Shared base layout for a planned block; callers add sizing (the week block
 * fills its slot, the month chip stretches to the cell) and interactivity.
 */
export const PLANNED_BLOCK_CLASS =
  "flex min-w-0 flex-col gap-0.5 overflow-hidden rounded border border-dashed px-1 py-0.5 text-left leading-tight @max-[5rem]/slot:items-center @max-[5rem]/slot:px-0";

/** The inner content of a planned block, shared by every variant. */
export function PlannedBlockBody({
  sportType,
  title,
  time,
  durationSeconds,
  compact,
  trailing,
  variant = "chip",
}: {
  sportType: string;
  title: string;
  /** Start time as `HH:mm`; omitted when a drag is outside a valid target. */
  time?: string;
  durationSeconds: number;
  /** Hide the time / duration line when too short to fit a second row. */
  compact?: boolean;
  /** Optional element pinned after the title (e.g. the month view's clock). */
  trailing?: React.ReactNode;
  variant?: "chip" | "card";
}) {
  const config = getSportConfig(sportType);
  const Icon = config.icon;
  return (
    <>
      <span className="flex min-w-0 items-center gap-1">
        <Icon className="size-3 shrink-0" style={{ color: config.color }} />
        <span
          className={cn(
            "text-foreground truncate font-medium @max-[5rem]/slot:hidden",
            variant === "card" ? "text-sm" : "text-xs",
          )}
        >
          {title}
        </span>
        {trailing}
      </span>
      {!compact && (
        <>
          <span className="hidden text-[11px] leading-none tabular-nums @max-[2.25rem]/slot:text-[10px] @min-[1.875rem]/slot:@max-[5rem]/slot:block">
            {formatCompactDuration(durationSeconds)}
          </span>
          <span
            className={cn(
              "text-muted-foreground truncate tabular-nums @max-[5rem]/slot:hidden",
              variant === "card" ? "text-xs" : "text-[11px]",
            )}
          >
            {time != null && <>{time} · </>}
            {formatCompactDuration(durationSeconds, { subHour: "min" })}
          </span>
        </>
      )}
    </>
  );
}
