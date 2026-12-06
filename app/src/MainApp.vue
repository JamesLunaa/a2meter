<script setup lang="ts">
import { computed, ref, watch } from "vue";
import DeathList from "./components/DeathList.vue";
import FightSummary from "./components/FightSummary.vue";
import PlayerDetail from "./components/PlayerDetail.vue";
import PlayerTable from "./components/PlayerTable.vue";
import SettingsPanel from "./components/SettingsPanel.vue";
import { resetFight, toggleView, useNotice, useSettings, useSnapshot } from "./backend";
import { clock, dur, short } from "./format";
import type { Encounter } from "./types";

type Tab = "live" | "fights" | "deaths" | "settings";
const tab = ref<Tab>("live");
const snap = useSnapshot();
const settings = useSettings();
const notice = useNotice();

// Live tab: the running fight, or the last finished one when idle.
const liveFight = computed<Encounter | null>(() => snap.value?.current ?? snap.value?.finished[0] ?? null);
const selectedPlayer = ref<number | null>(null);
const shownPlayer = computed(() => {
  const players = liveFight.value?.players ?? [];
  return players.find((p) => p.id === selectedPlayer.value) ?? players.find((p) => p.is_self) ?? players[0] ?? null;
});

const selectedFight = ref<number | null>(null);
const fight = computed(() => snap.value?.finished.find((f) => f.id === selectedFight.value) ?? snap.value?.finished[0] ?? null);
const fightPlayer = ref<number | null>(null);
watch(selectedFight, () => (fightPlayer.value = null));
const fightPlayerRow = computed(() => fight.value?.players.find((p) => p.id === fightPlayer.value) ?? null);

const allDeaths = computed(() => {
  const fights = [...(snap.value?.current ? [snap.value.current] : []), ...(snap.value?.finished ?? [])];
  return fights.flatMap((f) => f.deaths).sort((a, b) => b.at_ms - a.at_ms);
});

const statusText = computed(() => {
  const st = snap.value?.status;
  if (!st) return "Starting…";
  switch (st.state) {
    case "waiting_for_game": return "Waiting for Aion 2…";
    case "capturing": return st.game_connections ? "Capturing" : "Connected, waiting for game traffic…";
    case "replaying": return "Replaying a recording";
    case "finished": return "Stopped";
    case "error": return `Error: ${st.message}`;
    default: return "Starting…";
  }
});
const statusClass = computed(() => snap.value?.status.state ?? "starting");
</script>

<template>
  <div class="layout">
    <header>
      <span class="brand">a2meter</span>
      <nav>
        <button v-for="t in (['live', 'fights', 'deaths', 'settings'] as const)" :key="t" :class="{ active: tab === t }" @click="tab = t">
          {{ { live: "Live", fights: "Fights", deaths: "Deaths", settings: "Settings" }[t] }}
        </button>
      </nav>
      <span class="spacer" />
      <span class="status" :class="statusClass" :title="snap?.status.device">● {{ statusText }}</span>
      <button
        :disabled="!snap?.current"
        :title="snap?.current ? `End the current fight now (${settings.hotkeys.reset})` : 'No fight running'"
        @click="resetFight"
      >End fight</button>
      <button :title="`Show the overlay (${settings.hotkeys.toggle_view})`" @click="toggleView">Overlay</button>
    </header>

    <main>
      <p v-if="snap?.status.state === 'error'" class="error-box">{{ snap.status.message }}</p>
      <template v-if="tab === 'live'">
        <template v-if="liveFight">
          <FightSummary :fight="liveFight" :live="!!snap?.current" />
          <p v-if="!snap?.current" class="muted note">Showing the last fight. Your next hit starts a new one.</p>
          <PlayerTable :players="liveFight.players" :selected="shownPlayer?.id" @select="selectedPlayer = $event" />
          <PlayerDetail v-if="shownPlayer" :player="shownPlayer" class="gap" />
        </template>
        <p v-else class="muted empty">No fights yet. Start fighting and they'll show up here.</p>
      </template>

      <template v-else-if="tab === 'fights'">
        <p v-if="!snap?.finished.length" class="muted empty">No finished fights in this session.</p>
        <div v-else class="fights">
          <ul class="fight-list">
            <li v-for="f in snap.finished" :key="f.id" :class="{ active: f.id === fight?.id }" @click="selectedFight = f.id">
              <span class="num">{{ clock(f.start_ms) }}</span>
              <span class="target">{{ f.main_target ?? "Unknown" }}</span>
              <span class="num muted">{{ dur(f.duration_s) }} · {{ short(f.total_damage) }}</span>
            </li>
          </ul>
          <div v-if="fight" class="fight">
            <FightSummary :fight="fight" />
            <PlayerTable :players="fight.players" :selected="fightPlayer" @select="fightPlayer = $event" />
            <PlayerDetail v-if="fightPlayerRow" :player="fightPlayerRow" class="gap" />
            <h4 v-if="fight.deaths.length">Deaths</h4>
            <DeathList v-if="fight.deaths.length" :deaths="fight.deaths" />
          </div>
        </div>
      </template>

      <DeathList v-else-if="tab === 'deaths'" :deaths="allDeaths" />

      <template v-else>
        <SettingsPanel :settings="settings" />
        <p v-if="snap?.status.recording" class="muted gap">Recording to {{ snap.status.recording }}</p>
      </template>
    </main>
    <Transition name="fade">
      <div v-if="notice" class="toast">{{ notice }}</div>
    </Transition>
  </div>
</template>

<style scoped>
.toast {
  position: fixed;
  left: 50%;
  bottom: 20px;
  transform: translateX(-50%);
  padding: 8px 16px;
  background: var(--panel-2);
  border: 1px solid var(--accent);
  border-radius: var(--radius);
  box-shadow: 0 4px 16px rgba(0, 0, 0, 0.4);
}
.fade-enter-active,
.fade-leave-active {
  transition: opacity 0.2s;
}
.fade-enter-from,
.fade-leave-to {
  opacity: 0;
}
.layout {
  display: flex;
  flex-direction: column;
  height: 100vh;
}
header {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px 12px;
  background: var(--panel);
  border-bottom: 1px solid var(--line);
}
.brand {
  font-weight: 700;
  color: var(--accent);
  margin-right: 8px;
}
nav {
  display: flex;
  gap: 4px;
}
.spacer {
  flex: 1;
}
.status {
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  max-width: 40vw;
}
.status.capturing,
.status.replaying {
  color: var(--good);
}
.status.error {
  color: var(--bad);
}
.error-box {
  margin: 0 0 12px;
  padding: 10px 12px;
  border: 1px solid var(--bad);
  border-radius: var(--radius);
  color: var(--bad);
  white-space: pre-wrap;
  user-select: text;
}
main {
  flex: 1;
  overflow: auto;
  padding: 12px;
}
.gap {
  margin-top: 12px;
}
.note {
  margin: 0 0 8px;
}
.empty {
  margin-top: 40px;
  text-align: center;
}
.fights {
  display: grid;
  grid-template-columns: 240px 1fr;
  gap: 12px;
}
.fight-list {
  list-style: none;
  margin: 0;
  padding: 0;
  border: 1px solid var(--line);
  border-radius: var(--radius);
  overflow: auto;
  max-height: calc(100vh - 90px);
}
.fight-list li {
  display: grid;
  grid-template-columns: auto 1fr;
  gap: 2px 8px;
  padding: 6px 10px;
  border-bottom: 1px solid var(--line);
  cursor: pointer;
}
.fight-list li .num.muted {
  grid-column: 1 / -1;
  text-align: left;
}
.fight-list li.active {
  background: var(--panel-2);
}
.fight-list .target {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.fight {
  min-width: 0;
}
h4 {
  color: var(--muted);
  margin: 14px 0 4px;
}
</style>
