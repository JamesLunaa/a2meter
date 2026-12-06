<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { deleteFights, getFight, listFights, onHistoryChange } from "../backend";
import { dur, num, short, when } from "../format";
import type { Encounter, FightMeta } from "../types";
import DeathList from "./DeathList.vue";
import FightCompare from "./FightCompare.vue";
import FightSummary from "./FightSummary.vue";
import PlayerDetail from "./PlayerDetail.vue";
import PlayerTable from "./PlayerTable.vue";
import { useTargetView } from "../targets";

const PAGE = 100;
const periods = { all: "All time", today: "Today", week: "Last 7 days", month: "Last 30 days" } as const;
type Period = keyof typeof periods;

const target = ref("");
const period = ref<Period>("all");
const fights = ref<FightMeta[]>([]);
const total = ref(0);
const error = ref("");

const selectedId = ref<number | null>(null);
const fight = ref<Encounter | null>(null);
const playerId = ref<number | null>(null);
const view = useTargetView(fight);
const playerRow = computed(() => view.players.value.find((p) => p.id === playerId.value) ?? null);

// up to two fights ticked for comparing, oldest tick first
const picked = ref<number[]>([]);
const comparing = ref<[Encounter, Encounter] | null>(null);

function sinceMs(p: Period): number | undefined {
  const day = 86_400_000;
  if (p === "today") return new Date().setHours(0, 0, 0, 0);
  if (p === "week") return Date.now() - 7 * day;
  if (p === "month") return Date.now() - 30 * day;
  return undefined;
}

async function load(more = false) {
  try {
    const page = await listFights({
      target: target.value,
      since_ms: sinceMs(period.value),
      limit: PAGE,
      offset: more ? fights.value.length : 0,
    });
    fights.value = more ? [...fights.value, ...page.fights] : page.fights;
    total.value = page.total;
    error.value = "";
    if (selectedId.value === null && fights.value.length) select(fights.value[0].id);
  } catch (e) {
    error.value = String(e);
  }
}

async function select(id: number) {
  comparing.value = null;
  selectedId.value = id;
  playerId.value = null;
  fight.value = await getFight(id);
}

function togglePick(id: number) {
  picked.value = picked.value.includes(id)
    ? picked.value.filter((x) => x !== id)
    : [...picked.value, id].slice(-2);
}

async function compare() {
  const [a, b] = await Promise.all(picked.value.map(getFight));
  if (!a || !b) return;
  // older fight on the left
  comparing.value = a.start_ms <= b.start_ms ? [a, b] : [b, a];
}

async function remove() {
  if (selectedId.value === null) return;
  const id = selectedId.value;
  selectedId.value = null;
  fight.value = null;
  picked.value = picked.value.filter((x) => x !== id);
  await deleteFights([id]);
}

let typing: number | undefined;
watch(target, () => {
  window.clearTimeout(typing);
  typing = window.setTimeout(() => load(), 250);
});
watch(period, () => load());
onHistoryChange(async () => {
  await load();
  // a rename may have changed the open fight
  if (selectedId.value !== null && !comparing.value) fight.value = await getFight(selectedId.value);
});
load();
</script>

<template>
  <div class="history">
    <div class="toolbar">
      <input v-model="target" placeholder="Filter by target…" />
      <select v-model="period">
        <option v-for="(label, key) in periods" :key="key" :value="key">{{ label }}</option>
      </select>
      <span class="muted">{{ total }} fight{{ total === 1 ? "" : "s" }}</span>
      <span class="spacer" />
      <span v-if="picked.length < 2" class="muted">Tick two fights to compare</span>
      <button :disabled="picked.length < 2" @click="compare">Compare</button>
    </div>
    <p v-if="error" class="error">{{ error }}</p>

    <p v-if="!fights.length && !error" class="muted empty">
      {{ target || period !== "all" ? "No fights match." : "No saved fights yet. Finished fights are saved here automatically." }}
    </p>
    <div v-else class="body">
      <ul class="fight-list">
        <li
          v-for="f in fights"
          :key="f.id"
          :class="{ active: f.id === selectedId && !comparing }"
          @click="select(f.id)"
        >
          <input
            type="checkbox"
            :checked="picked.includes(f.id)"
            title="Pick for comparing"
            @click.stop="togglePick(f.id)"
          />
          <span class="target">{{ f.target ?? "Unknown" }}</span>
          <span class="num muted">{{ when(f.start_ms) }}</span>
          <span class="meta muted">
            {{ dur(f.duration_s) }} · {{ short(f.total_damage) }}<template v-if="f.self_dps !== null"> · you {{ num(f.self_dps) }} dps</template>
          </span>
        </li>
        <li v-if="fights.length < total" class="more" @click="load(true)">Load more ({{ total - fights.length }})</li>
      </ul>

      <div class="detail">
        <FightCompare v-if="comparing" :a="comparing[0]" :b="comparing[1]" @close="comparing = null" />
        <template v-else-if="fight">
          <div class="head">
            <span class="muted">{{ when(fight.start_ms) }}</span>
            <span class="spacer" />
            <button class="danger" @click="remove">Delete fight</button>
          </div>
          <FightSummary v-model:target-id="view.targetId.value" :fight="fight" />
          <PlayerTable :players="view.players.value" :selected="playerId" @select="playerId = $event" />
          <PlayerDetail v-if="playerRow" :player="playerRow" class="gap" />
          <h4 v-if="fight.deaths.length">Deaths</h4>
          <DeathList v-if="fight.deaths.length" :deaths="fight.deaths" />
        </template>
      </div>
    </div>
  </div>
</template>

<style scoped>
.toolbar,
.head {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-bottom: 10px;
}
.toolbar input {
  width: 220px;
}
.spacer {
  flex: 1;
}
.error {
  color: var(--bad);
}
.empty {
  margin-top: 40px;
  text-align: center;
}
.body {
  display: grid;
  grid-template-columns: 260px 1fr;
  gap: 12px;
}
.fight-list {
  list-style: none;
  margin: 0;
  padding: 0;
  border: 1px solid var(--line);
  border-radius: var(--radius);
  overflow: auto;
  max-height: calc(100vh - 130px);
}
.fight-list li {
  display: grid;
  grid-template-columns: auto 1fr auto;
  align-items: center;
  gap: 2px 8px;
  padding: 6px 10px;
  border-bottom: 1px solid var(--line);
  cursor: pointer;
}
.fight-list li:hover {
  background: rgba(255, 255, 255, 0.03);
}
.fight-list li.active {
  background: var(--panel-2);
}
.fight-list input {
  margin: 0;
}
.fight-list .target {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.fight-list .meta {
  grid-column: 2 / -1;
  font-size: 12px;
}
.fight-list .more {
  display: block;
  text-align: center;
  color: var(--accent);
}
.detail {
  min-width: 0;
}
.danger:hover {
  border-color: var(--bad);
  color: var(--bad);
}
.gap {
  margin-top: 12px;
}
h4 {
  color: var(--muted);
  margin: 14px 0 4px;
}
</style>
