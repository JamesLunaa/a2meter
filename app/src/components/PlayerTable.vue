<script setup lang="ts">
import { computed } from "vue";
import { num, pct, short } from "../format";
import type { PlayerRow } from "../types";

const props = defineProps<{ players: PlayerRow[]; selected?: number | null }>();
// once the game's party list is known, players outside it are dimmed
const partyKnown = computed(() => props.players.some((p) => p.in_party && !p.is_self));
defineEmits<{ select: [id: number] }>();
</script>

<template>
  <table>
    <thead>
      <tr>
        <th class="left">#</th>
        <th class="left">Name</th>
        <th>DPS</th>
        <th>Damage</th>
        <th>Share</th>
        <th title="Critical hits">Crit</th>
        <th title="Back attacks">Back</th>
        <th title="Perfect hits">Perf</th>
        <th title="Hits the target blocked">Block</th>
        <th title="Attacks the target evaded">Evade</th>
        <th title="Effective healing (overheal excluded)">Heal</th>
        <th>HPS</th>
        <th title="Damage taken">Taken</th>
        <th title="Deaths">†</th>
      </tr>
    </thead>
    <tbody>
      <tr
        v-for="(p, i) in players"
        :key="p.id"
        class="share-row clickable"
        :class="{ self: p.is_self, selected: p.id === selected, outsider: partyKnown && !p.in_party }"
        :title="partyKnown && !p.in_party ? 'Not in your party' : undefined"
        :style="{ '--share': `${(p.share * 100).toFixed(1)}%` }"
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
.outsider {
  opacity: 0.55;
}
.bad {
  color: var(--bad);
}
</style>
