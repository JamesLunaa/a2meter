<script setup lang="ts">
import { computed } from "vue";
import { dur, num, short } from "../format";
import type { Encounter } from "../types";

const props = defineProps<{ fight: Encounter }>();
const partyDps = computed(() => props.fight.total_damage / Math.max(props.fight.duration_s, 1));
</script>

<template>
  <div class="summary">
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
</style>
