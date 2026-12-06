<script setup lang="ts">
import { computed } from "vue";
import { dur, num, pct, short, when } from "../format";
import type { Encounter, PlayerRow } from "../types";

// `a` is the older fight; differences are shown as b relative to a.
const props = defineProps<{ a: Encounter; b: Encounter }>();
defineEmits<{ close: [] }>();

const partyDps = (f: Encounter) => f.total_damage / Math.max(f.duration_s, 1);
const selfDps = (f: Encounter) => f.players.find((p) => p.is_self)?.dps ?? null;

interface Line {
  label: string;
  a: number | null;
  b: number | null;
  show: (n: number) => string;
  /** true when a lower value is the better one (time, deaths) */
  lowerIsBetter?: boolean;
}

const lines = computed<Line[]>(() => [
  { label: "Duration", a: props.a.duration_s, b: props.b.duration_s, show: dur, lowerIsBetter: true },
  { label: "Total damage", a: props.a.total_damage, b: props.b.total_damage, show: num },
  { label: "Party DPS", a: partyDps(props.a), b: partyDps(props.b), show: num },
  { label: "Your DPS", a: selfDps(props.a), b: selfDps(props.b), show: num },
  { label: "Deaths", a: props.a.deaths.length, b: props.b.deaths.length, show: num, lowerIsBetter: true },
]);

interface PlayerPair {
  name: string;
  isSelf: boolean;
  a?: PlayerRow;
  b?: PlayerRow;
}

// players matched by name (actor ids change between fights), by best DPS
const players = computed<PlayerPair[]>(() => {
  const byName = new Map<string, PlayerPair>();
  const add = (p: PlayerRow, side: "a" | "b") => {
    const pair = byName.get(p.name) ?? { name: p.name, isSelf: false };
    pair[side] = p;
    pair.isSelf ||= p.is_self;
    byName.set(p.name, pair);
  };
  props.a.players.forEach((p) => add(p, "a"));
  props.b.players.forEach((p) => add(p, "b"));
  const best = (x: PlayerPair) => Math.max(x.a?.dps ?? 0, x.b?.dps ?? 0);
  return [...byName.values()].sort((x, y) => best(y) - best(x));
});

/** "+12%" of b over a, or "" when there's nothing to compare. */
function change(a: number | null | undefined, b: number | null | undefined): string {
  if (a == null || b == null || a === 0) return "";
  const d = (b - a) / a;
  return `${d >= 0 ? "+" : ""}${Math.round(d * 100)}%`;
}

function tone(a: number | null | undefined, b: number | null | undefined, lowerIsBetter = false) {
  if (a == null || b == null || a === b) return "";
  return b > a !== lowerIsBetter ? "up" : "down";
}

const rate = (p: PlayerRow | undefined, k: "critical_rate" | "back_rate" | "perfect_rate") =>
  p ? pct(p[k]) : "–";
</script>

<template>
  <div class="compare">
    <div class="head">
      <h3>Compare</h3>
      <span class="spacer" />
      <button @click="$emit('close')">Close</button>
    </div>

    <table class="sides">
      <thead>
        <tr>
          <th class="left" />
          <th>A · {{ a.main_target ?? "Unknown" }}<div class="muted sub">{{ when(a.start_ms) }}</div></th>
          <th>B · {{ b.main_target ?? "Unknown" }}<div class="muted sub">{{ when(b.start_ms) }}</div></th>
          <th>B vs A</th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="l in lines" :key="l.label">
          <td class="left muted">{{ l.label }}</td>
          <td class="num">{{ l.a == null ? "–" : l.show(l.a) }}</td>
          <td class="num">{{ l.b == null ? "–" : l.show(l.b) }}</td>
          <td class="num" :class="tone(l.a, l.b, l.lowerIsBetter)">{{ change(l.a, l.b) }}</td>
        </tr>
      </tbody>
    </table>

    <h4>Players</h4>
    <table>
      <thead>
        <tr>
          <th class="left">Name</th>
          <th>DPS A</th>
          <th>DPS B</th>
          <th>B vs A</th>
          <th>Damage A</th>
          <th>Damage B</th>
          <th title="Critical hits, A → B">Crit</th>
          <th title="Back attacks, A → B">Back</th>
          <th title="Perfect hits, A → B">Perf</th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="p in players" :key="p.name" :class="{ self: p.isSelf }">
          <td class="left name">{{ p.name }}</td>
          <td class="num">{{ p.a ? num(p.a.dps) : "–" }}</td>
          <td class="num">{{ p.b ? num(p.b.dps) : "–" }}</td>
          <td class="num" :class="tone(p.a?.dps, p.b?.dps)">{{ change(p.a?.dps, p.b?.dps) }}</td>
          <td class="num muted">{{ p.a ? short(p.a.damage) : "–" }}</td>
          <td class="num muted">{{ p.b ? short(p.b.damage) : "–" }}</td>
          <td class="num">{{ rate(p.a, "critical_rate") }} → {{ rate(p.b, "critical_rate") }}</td>
          <td class="num">{{ rate(p.a, "back_rate") }} → {{ rate(p.b, "back_rate") }}</td>
          <td class="num">{{ rate(p.a, "perfect_rate") }} → {{ rate(p.b, "perfect_rate") }}</td>
        </tr>
      </tbody>
    </table>
  </div>
</template>

<style scoped>
.head {
  display: flex;
  align-items: center;
  margin-bottom: 8px;
}
h3 {
  margin: 0;
}
.spacer {
  flex: 1;
}
.sides {
  max-width: 640px;
}
.sub {
  font-weight: 400;
  font-size: 12px;
}
h4 {
  color: var(--muted);
  margin: 18px 0 4px;
}
.up {
  color: var(--good);
}
.down {
  color: var(--bad);
}
.self .name {
  color: var(--self);
}
</style>
