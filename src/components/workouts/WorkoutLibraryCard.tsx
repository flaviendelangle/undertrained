import type { ComponentProps, ReactNode } from "react";

import { Clock3Icon } from "lucide-react";

import { ResponsiveDialogTrigger } from "~/components/ui/responsive-dialog";

import { WorkoutMiniPreview } from "./WorkoutMiniPreview";

export function WorkoutLibraryGrid({ children }: { children: ReactNode }) {
  return (
    <div className="grid grid-cols-[repeat(auto-fill,minmax(min(100%,16rem),1fr))] gap-4">
      {children}
    </div>
  );
}

/** Shared dimensions for personal workouts and built-in tests. */
export function WorkoutLibraryCard({
  profile,
  name,
  duration,
  actions,
  children,
}: {
  profile: ComponentProps<typeof WorkoutMiniPreview>["profile"];
  name: string;
  duration: string;
  actions: ReactNode;
  children: ReactNode;
}) {
  return (
    <article className="border-border bg-card relative flex min-w-0 flex-col overflow-hidden rounded-lg border">
      <div className="bg-muted/30 h-26 px-3 py-2">
        <WorkoutMiniPreview profile={profile} />
      </div>
      <div className="flex min-h-22 flex-col items-start gap-1 p-3">
        <div className="flex w-full items-center justify-between gap-2">
          <ResponsiveDialogTrigger
            render={
              <button
                type="button"
                className="hover:text-primary focus-visible:after:ring-ring truncate text-left text-sm font-semibold after:absolute after:inset-0 after:rounded-lg focus-visible:outline-none focus-visible:after:ring-2 focus-visible:after:ring-inset"
              />
            }
          >
            {name}
          </ResponsiveDialogTrigger>
          <div className="-my-1.5 -mr-1.5 shrink-0">{actions}</div>
        </div>
        <div className="text-muted-foreground flex items-center gap-1.5 text-xs tabular-nums">
          <Clock3Icon className="size-3" aria-hidden />
          {duration}
        </div>
        {children}
      </div>
    </article>
  );
}
