// "Damage vs": a fight seen against all targets or just one of them.
import { computed, ref, watch, type Ref } from "vue";
import type { Encounter, PlayerRow, TargetSummary } from "./types";

/** Selected target id, or null for all targets. Resets when the fight changes. */
export function useTargetView(fight: Ref<Encounter | null>) {
  const targetId = ref<number | null>(null);
  watch(
    () => fight.value?.id,
    () => (targetId.value = null),
  );

  const targets = computed<TargetSummary[]>(() => fight.value?.targets ?? []);
  const target = computed(() => targets.value.find((t) => t.id === targetId.value) ?? null);

  /** Player rows for the table: damage columns switch to the chosen target. */
  const players = computed<PlayerRow[]>(() => {
    const all = fight.value?.players ?? [];
    const t = target.value;
    if (!t) return all;
    return t.players.flatMap((tp) => {
      const p = all.find((row) => row.id === tp.id);
      return p ? [{ ...p, ...tp, active_s: Math.min(p.active_s, t.duration_s) }] : [];
    });
  });

  return { targetId, targets, target, players };
}
