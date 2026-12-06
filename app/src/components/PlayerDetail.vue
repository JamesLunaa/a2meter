<script setup lang="ts">
import { computed } from "vue";
import { dur, num, pct, short } from "../format";
import type { PlayerRow } from "../types";

const props = defineProps<{ player: PlayerRow }>();
const rates = computed(() => [
  ["Critical", props.player.critical_rate],
  ["Back attack", props.player.back_rate],
  ["Perfect", props.player.perfect_rate],
  ["Double damage", props.player.double_rate],
  ["Blocked", props.player.block_rate],
  ["Parried", props.player.parry_rate],
  ["Evaded", props.player.evade_rate],
] as const);
</script>

<template>
  <section class="detail">
    <h3 :class="{ self: player.is_self }">{{ player.name }}</h3>
    <div class="grid">
      <div class="block">
        <h4>Damage</h4>
        <dl>
          <dt>Total</dt><dd class="num">{{ num(player.damage) }}</dd>
          <dt>DPS</dt><dd class="num">{{ num(player.dps) }}</dd>
          <dt>Active</dt><dd class="num">{{ dur(player.active_s) }}</dd>
          <dt>Hits / attempts</dt><dd class="num">{{ num(player.hits) }} / {{ num(player.attempts) }}</dd>
          <dt>Taken</dt><dd class="num">{{ num(player.damage_taken) }}</dd>
        </dl>
      </div>
      <div class="block">
        <h4>Hit types</h4>
        <dl>
          <template v-for="[label, value] in rates" :key="label">
            <dt>{{ label }}</dt><dd class="num">{{ pct(value) }}</dd>
          </template>
        </dl>
      </div>
      <div class="block">
        <h4>Healing</h4>
        <dl>
          <dt>Effective</dt><dd class="num">{{ num(player.heal_effective) }}</dd>
          <dt>HPS</dt><dd class="num">{{ num(player.hps) }}</dd>
          <dt>Overheal</dt><dd class="num">{{ num(player.overheal) }}</dd>
        </dl>
        <h4 v-if="player.heals_given.length">Healed</h4>
        <dl>
          <template v-for="h in player.heals_given" :key="h.id">
            <dt>{{ h.name }}</dt><dd class="num">{{ short(h.effective) }}</dd>
          </template>
        </dl>
        <h4>Buffs given</h4>
        <dl>
          <dt title="New buffs cast on other party members">Total</dt><dd class="num">{{ num(player.buffs_given) }}</dd>
          <template v-for="b in player.buffs_given_to" :key="b.id">
            <dt>{{ b.name }}</dt><dd class="num">{{ num(b.count) }}</dd>
          </template>
        </dl>
      </div>
    </div>
  </section>
</template>

<style scoped>
.detail {
  background: var(--panel);
  border: 1px solid var(--line);
  border-radius: var(--radius);
  padding: 10px 14px;
}
h3 {
  margin: 0 0 8px;
  font-size: 15px;
}
h3.self {
  color: var(--self);
}
h4 {
  margin: 0 0 4px;
  font-size: 12px;
  color: var(--muted);
  font-weight: 600;
}
.grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
  gap: 14px;
}
dl {
  display: grid;
  grid-template-columns: 1fr auto;
  gap: 2px 12px;
  margin: 0 0 8px;
}
dt {
  color: var(--muted);
}
dd {
  margin: 0;
}
</style>
