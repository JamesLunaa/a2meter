<script lang="ts">
import { ref } from "vue";
import type { PlayerRow } from "../types";

type SortKey = "dps" | "damage" | "critical_rate" | "back_rate" | "perfect_rate" | "block_rate" | "evade_rate"
  | "heal_effective" | "hps" | "damage_taken" | "deaths";
// shared by every table (live and history), kept for the session
const sortKey = ref<SortKey>("damage");
// amount columns color the row bar by their own share; rate columns keep the damage share
const amounts: Partial<Record<SortKey, (p: PlayerRow) => number>> = {
  dps: (p) => p.damage,
  damage: (p) => p.damage,
  heal_effective: (p) => p.heal_effective,
  hps: (p) => p.heal_effective,
  damage_taken: (p) => p.damage_taken,
  deaths: (p) => p.deaths,
};
</script>

<script setup lang="ts">
import { computed } from "vue";
import { num, pct, short } from "../format";

const props = defineProps<{ players: PlayerRow[]; selected?: number | null }>();
// once the game's party list is known, players outside it are dimmed
const partyKnown = computed(() => props.players.some((p) => p.in_party && !p.is_self));
defineEmits<{ select: [id: number] }>();

const rows = computed(() => {
  const key = sortKey.value;
  const amount = amounts[key] ?? ((p: PlayerRow) => p.damage);
  const total = props.players.reduce((sum, p) => sum + amount(p), 0);
  return [...props.players]
    .sort((a, b) => b[key] - a[key] || b.damage - a.damage)
    .map((p) => ({ p, bar: total > 0 ? amount(p) / total : 0 }));
});
const columns: [SortKey, string, string?][] = [
  ["dps", "DPS"],
  ["damage", "Damage"],
];
const after: [SortKey, string, string?][] = [
  ["critical_rate", "Crit", "Critical hits"],
  ["back_rate", "Back", "Back attacks"],
  ["perfect_rate", "Perf", "Perfect hits"],
  ["block_rate", "Block", "Hits the target blocked"],
  ["evade_rate", "Evade", "Attacks the target evaded"],
  ["heal_effective", "Heal", "Effective healing (overheal excluded)"],
  ["hps", "HPS"],
  ["damage_taken", "Taken", "Damage taken"],
  ["deaths", "†", "Deaths"],
];
</script>

<template>
  <table>
    <thead>
      <tr>
        <th class="left">#</th>
        <th class="left">Name</th>
        <th
          v-for="[key, label, title] in columns"
          :key="key"
          class="sortable"
          :class="{ sorted: sortKey === key }"
          :title="`${title ?? label}: click to rank by it`"
          @click="sortKey = key"
        >{{ label }}</th>
        <th title="Share of the party's damage (click to rank by damage)" class="sortable" @click="sortKey = 'damage'">Share</th>
        <th
          v-for="[key, label, title] in after"
          :key="key"
          class="sortable"
          :class="{ sorted: sortKey === key }"
          :title="`${title ?? label}: click to rank by it`"
          @click="sortKey = key"
        >{{ label }}</th>
      </tr>
    </thead>
    <tbody>
      <tr
        v-for="({ p, bar }, i) in rows"
        :key="p.id"
        class="share-row clickable"
        :class="{ self: p.is_self, selected: p.id === selected, outsider: partyKnown && !p.in_party }"
        :title="partyKnown && !p.in_party ? 'Not in your party' : undefined"
        :style="{ '--share': `${(bar * 100).toFixed(1)}%` }"
        @click="$emit('select', p.id)"
      >
        <td class="left muted">{{ i + 1 }}</td>
        <td class="left name">{{ p.name }}</td>
        <td class="num">{{ num(p.dps) }}</td>
        <td class="num">{{ short(p.damage) }}</td>
        <td class="num">{{ pct(p.share) }}</td>
        <td class="num">{{ pct(p.critical_rate) }}</td>
        <td class="num">{{ pct(p.back_rate) }}</td>
        <td class="num">{{ pct(p.perfect_rate) }}</td>
        <td class="num">{{ pct(p.block_rate) }}</td>
        <td class="num">{{ pct(p.evade_rate) }}</td>
        <td class="num">{{ short(p.heal_effective) }}</td>
        <td class="num">{{ num(p.hps) }}</td>
        <td class="num">{{ short(p.damage_taken) }}</td>
        <td class="num" :class="{ bad: p.deaths > 0 }">{{ p.deaths || "" }}</td>
      </tr>
    </tbody>
  </table>
</template>

<style scoped>
.sortable {
  cursor: pointer;
  user-select: none;
}
.sortable:hover,
.sorted {
  color: var(--accent);
}
.outsider {
  opacity: 0.55;
}
.bad {
  color: var(--bad);
}
</style>
