<script setup lang="ts">
import { computed } from "vue";
import { dur, num, short } from "../format";
import type { Encounter } from "../types";

// `state` adds a Live/Ended tag (the Live tab shows the last fight once one ends).
const props = defineProps<{ fight: Encounter; state?: "live" | "ended" }>();
const partyDps = computed(() => props.fight.total_damage / Math.max(props.fight.duration_s, 1));
</script>

<template>
  <div class="summary">
    <span v-if="state" class="tag" :class="{ on: state === 'live' }">{{ state === "live" ? "● Live" : "Ended" }}</span>
    <span class="target">{{ fight.main_target ?? "Unknown target" }}</span>
    <span><span class="muted">Time</span> <span class="num">{{ dur(fight.duration_s) }}</span></span>
    <span><span class="muted">Total</span> <span class="num">{{ short(fight.total_damage) }}</span></span>
    <span><span class="muted">Party DPS</span> <span class="num">{{ num(partyDps) }}</span></span>
    <span v-if="fight.deaths.length" class="bad">{{ fight.deaths.length }} death{{ fight.deaths.length > 1 ? "s" : "" }}</span>
  </div>
</template>

<style scoped>
.summary {
  display: flex;
  flex-wrap: wrap;
  gap: 18px;
  align-items: baseline;
  padding: 4px 0 10px;
}
.target {
  font-size: 16px;
  font-weight: 600;
}
.bad {
  color: var(--bad);
}
.tag {
  align-self: center;
  padding: 1px 8px;
  border: 1px solid var(--line);
  border-radius: 999px;
  font-size: 12px;
  color: var(--muted);
}
.tag.on {
  border-color: var(--good);
  color: var(--good);
}
</style>
