import { useMemo } from "react";

import { ResponsiveDialog } from "~/components/ui/responsive-dialog";
import { useCreateStructuredWorkout } from "~/hooks/structuredWorkouts";
import { useAthleteId } from "~/hooks/useAthleteId";
import { useRiderSettingsTimeline } from "~/hooks/useRiderSettings";
import { useT } from "~/i18n/useT";
import {
  BUILT_IN_WORKOUT_IDS,
  builtInWorkout,
} from "~/utils/structuredWorkout/builtIn";

import { WorkoutActionsMenu } from "./WorkoutActionsMenu";
import { WorkoutLibraryCard, WorkoutLibraryGrid } from "./WorkoutLibraryCard";
import { WorkoutPreviewContent } from "./WorkoutPreviewContent";

export function BuiltInWorkouts({ search }: { search: string }) {
  const t = useT();
  const athleteId = useAthleteId();
  const { currentSettings } = useRiderSettingsTimeline();
  const duplicate = useCreateStructuredWorkout();
  const workouts = useMemo(
    () =>
      BUILT_IN_WORKOUT_IDS.map((id) =>
        builtInWorkout(id, currentSettings.ftp, t),
      ),
    [currentSettings.ftp, t],
  );
  const filtered = workouts.filter((w) =>
    w.name.toLocaleLowerCase().includes(search.trim().toLocaleLowerCase()),
  );
  return (
    <section
      aria-labelledby="built-in-workouts"
      className="border-border mt-8 border-t pt-6"
    >
      <h2 id="built-in-workouts" className="text-lg font-semibold">
        {t("workouts.builtIn.title")}
      </h2>
      <p className="text-muted-foreground mt-1 mb-4 text-sm">
        {t("workouts.builtIn.description")}
      </p>
      {filtered.length === 0 && (
        <p className="text-muted-foreground text-sm">{t("workouts.noMatch")}</p>
      )}
      <WorkoutLibraryGrid>
        {filtered.map((workout) => (
          <ResponsiveDialog key={workout.id}>
            <WorkoutLibraryCard
              profile={workout.profile}
              name={workout.name}
              duration={workout.durationLabel}
              actions={
                <WorkoutActionsMenu
                  name={workout.name}
                  pending={duplicate.isPending}
                  onDuplicate={() => {
                    duplicate.mutate({
                      athleteId,
                      name: `${workout.name} (2)`,
                      description: workout.description,
                      sport: workout.structure.sport,
                      structure: workout.structure,
                      ftpAtSave: Math.round(workout.referenceFtp),
                    });
                  }}
                />
              }
            >
              <span className="bg-primary/10 text-primary rounded px-1.5 py-0.5 text-[11px] leading-3 font-medium">
                {t("workouts.builtIn.badge")}
              </span>
            </WorkoutLibraryCard>
            <WorkoutPreviewContent
              name={workout.name}
              description={workout.description}
              structure={workout.structure}
              startHref={`/workouts/live?builtinWorkout=${workout.id}`}
            />
          </ResponsiveDialog>
        ))}
      </WorkoutLibraryGrid>
    </section>
  );
}
