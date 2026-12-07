<script setup lang="ts">
import { computed, ref } from "vue";
import {
  setBossOnly,
  setClickThrough,
  setCounting,
  setOverlayMetric,
  setOverlayOpacity,
  setOverlaySort,
  toggleView,
  useNotice,
  useSettings,
  useSnapshot,
  useViewState,
} from "./backend";
import { dur, num, short } from "./format";
import type { OverlaySort, PlayerRow } from "./types";

const snap = useSnapshot();
const settings = useSettings();
const view = useViewState();
const notice = useNotice();

const fight = computed(() => snap.value?.current ?? snap.value?.finished[0] ?? null);
// ranked by the chosen column; the bar behind a row is its share of that column
const sortBy: Record<OverlaySort, (p: PlayerRow) => number> = {
  damage: (p) => p.damage,
  heal: (p) => p.heal_effective,
  taken: (p) => p.damage_taken,
};
const sort = computed(() => settings.value.overlay_sort);
function setSort(s: OverlaySort) {
  settings.value.overlay_sort = s;
  setOverlaySort(s);
}
const rows = computed(() => {
  const key = sortBy[sort.value];
  const active = (fight.value?.players ?? []).filter((p) => p.damage > 0 || p.heal_effective > 0 || p.damage_taken > 0);
  const total = active.reduce((sum, p) => sum + key(p), 0);
  return [...active]
    .sort((a, b) => key(b) - key(a))
    .slice(0, 8)
    .map((p) => ({ p, share: total > 0 ? key(p) / total : 0 }));
});
// opacity: applied at once, saved shortly after the last change
const showOpacity = ref(false);
let saving: number | undefined;
function setOpacity(value: number) {
  const v = Math.min(1, Math.max(0.3, Math.round(value * 100) / 100));
  settings.value.overlay_opacity = v;
  window.clearTimeout(saving);
  saving = window.setTimeout(() => setOverlayOpacity(v), 400);
}
function wheelOpacity(e: WheelEvent) {
  setOpacity(settings.value.overlay_opacity + (e.deltaY < 0 ? 0.05 : -0.05));
}

const showDamage = computed(() => settings.value.overlay_metric === "damage");
function toggleMetric() {
  const metric = showDamage.value ? "dps" : "damage";
  settings.value.overlay_metric = metric;
  setOverlayMetric(metric);
}

const bossOnly = computed(() => settings.value.boss_only);
function toggleBossOnly() {
  settings.value.boss_only = !bossOnly.value;
  setBossOnly(settings.value.boss_only);
}

const counting = computed(() => snap.value?.status.counting ?? true);
const idleText = computed(() => {
  if (!counting.value) return "Paused";
  if (bossOnly.value && snap.value?.status.state !== "waiting_for_game" && snap.value?.status.state !== "error") {
    return "Waiting for a boss…";
  }
  switch (snap.value?.status.state) {
    case "waiting_for_game": return "Waiting for Aion 2…";
    case "error": return "Error, open the window for details";
    default: return "No fight yet";
  }
});
</script>

<template>
  <div class="overlay" :style="{ '--opacity': settings.overlay_opacity, zoom: settings.overlay_scale }">
    <div class="bar" data-tauri-drag-region>
      <span v-if="notice" class="target notice" data-tauri-drag-region>{{ notice }}</span>
      <template v-else-if="fight">
        <span v-if="!counting" class="ended paused" data-tauri-drag-region>Paused</span>
        <span v-else-if="!snap?.current" class="ended" data-tauri-drag-region>Ended</span>
        <span class="target" data-tauri-drag-region>{{ fight.main_target ?? "Fight" }}</span>
        <span class="num" data-tauri-drag-region>{{ dur(fight.duration_s) }}</span>
        <span class="num" data-tauri-drag-region>{{ short(fight.total_damage) }}</span>
      </template>
      <span v-else class="target muted" data-tauri-drag-region>{{ idleText }}</span>
      <button
        class="metric"
        :title="showDamage ? 'Showing total damage (click for DPS)' : 'Showing DPS (click for total damage)'"
        @click="toggleMetric"
      >{{ showDamage ? "DMG" : "DPS" }}</button>
      <button
        class="icon boss"
        :class="{ on: bossOnly }"
        :title="bossOnly ? 'Boss fights only: other NPCs are ignored (click to count all fights)' : 'Counting all fights (click for boss fights only)'"
        @click="toggleBossOnly"
      >{{ bossOnly ? "★" : "☆" }}</button>
      <button
        class="icon"
        :class="{ on: !counting }"
        :title="`${counting ? 'Pause' : 'Start'} counting (${settings.hotkeys.counting})`"
        @click="setCounting(!counting)"
      >{{ counting ? "⏸" : "▶" }}</button>
      <button
        class="icon"
        :class="{ on: showOpacity }"
        title="Opacity (click for a slider, or scroll here)"
        @click="showOpacity = !showOpacity"
        @wheel.prevent="wheelOpacity"
      >◐</button>
      <button class="icon" :title="`Open the window (${settings.hotkeys.toggle_view})`" @click="toggleView">▣</button>
      <button
        class="lock icon"
        :class="{ on: view.click_through }"
        :title="`Click-through (${settings.hotkeys.click_through})`"
        @click="setClickThrough(!view.click_through)"
      >{{ view.click_through ? "🔒" : "🔓" }}</button>
    </div>
    <div v-if="showOpacity" class="opacity">
      <span class="muted">Opacity</span>
      <input
        type="range"
        min="0.3"
        max="1"
        step="0.05"
        :value="settings.overlay_opacity"
        @input="setOpacity(Number(($event.target as HTMLInputElement).value))"
      />
      <span class="num">{{ Math.round(settings.overlay_opacity * 100) }}%</span>
    </div>
    <div v-if="rows.length" class="row head muted">
      <span></span>
      <span></span>
      <button class="col" :class="{ on: sort === 'damage' }" title="Rank by damage" @click="setSort('damage')">
        {{ showDamage ? "Damage" : "DPS" }}
      </button>
      <button class="col" :class="{ on: sort === 'heal' }" title="Rank by effective healing (overheal excluded)" @click="setSort('heal')">
        {{ showDamage ? "Heal" : "HPS" }}
      </button>
      <button class="col" :class="{ on: sort === 'taken' }" title="Rank by damage taken" @click="setSort('taken')">Taken</button>
    </div>
    <div
      v-for="({ p, share }, i) in rows"
      :key="p.id"
      class="row share-row"
      :class="{ self: p.is_self, stale: !snap?.current }"
      :style="{ '--share': `${(share * 100).toFixed(1)}%` }"
      :title="`${Math.round(share * 100)}% of the party's ${sort === 'damage' ? 'damage' : sort === 'heal' ? 'healing' : 'damage taken'}`"
    >
      <span class="rank muted">{{ i + 1 }}</span>
      <span class="name">{{ p.name }}</span>
      <span class="num" :class="{ dim: sort !== 'damage' }">{{ showDamage ? short(p.damage) : num(p.dps) }}</span>
      <span class="num" :class="{ dim: sort !== 'heal' }">{{ showDamage ? short(p.heal_effective) : num(p.hps) }}</span>
      <span class="num" :class="{ dim: sort !== 'taken' }">{{ short(p.damage_taken) }}</span>
    </div>
  </div>
</template>

<style scoped>
.overlay {
  background: rgba(18, 20, 26, var(--opacity));
  border: 1px solid rgba(255, 255, 255, 0.08);
  border-radius: 6px;
  overflow: hidden;
  min-height: 100vh;
  user-select: none;
}
.bar {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 4px 6px 4px 8px;
  font-size: 12px;
  background: rgba(0, 0, 0, 0.25);
  cursor: move;
}
.target {
  flex: 1;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.notice {
  color: var(--accent);
}
.ended.paused {
  color: var(--accent);
}
.ended {
  color: var(--muted);
  font-size: 11px;
  text-transform: uppercase;
}
.icon {
  background: none;
  border: none;
  padding: 0 2px;
  font-size: 12px;
  opacity: 0.6;
}
.icon:hover {
  opacity: 1;
}
.metric {
  background: none;
  border: 1px solid rgba(255, 255, 255, 0.15);
  border-radius: 3px;
  padding: 0 3px;
  font-size: 10px;
  font-weight: 600;
  color: var(--muted);
}
.metric:hover {
  color: inherit;
}
.icon.boss.on {
  color: var(--accent);
}
.lock.on,
.icon.on {
  opacity: 1;
}
.opacity {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 3px 8px 5px;
  font-size: 12px;
  background: rgba(0, 0, 0, 0.25);
}
.opacity input {
  flex: 1;
  min-width: 0;
}
.row {
  display: grid;
  grid-template-columns: 16px 1fr 58px 50px 46px;
  gap: 6px;
  padding: 3px 8px;
  font-size: 12.5px;
  text-shadow: 0 1px 1px rgba(0, 0, 0, 0.6);
}
.row.stale {
  opacity: 0.6;
}
.name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.row.head {
  padding-top: 2px;
  padding-bottom: 0;
  font-size: 10.5px;
  text-shadow: none;
}
.col {
  background: none;
  border: none;
  padding: 0;
  text-align: right;
  font-size: inherit;
  color: inherit;
  cursor: pointer;
}
.col:hover,
.col.on {
  color: var(--accent);
}
.dim {
  opacity: 0.7;
}
</style>
