<script setup lang="ts">
import { ref, watch } from "vue";
import { deleteAllFights, exportNpcs, getSettings, saveSettings } from "../backend";
import type { Settings } from "../types";

const props = defineProps<{ settings: Settings }>();
const draft = ref<Settings>(structuredClone(props.settings));
const message = ref("");
watch(() => props.settings, (s) => (draft.value = structuredClone(s)));

// "Delete all history" needs a second click within 4 s
const confirmDelete = ref(false);
let confirmTimer: number | undefined;
async function deleteHistory() {
  if (!confirmDelete.value) {
    confirmDelete.value = true;
    confirmTimer = window.setTimeout(() => (confirmDelete.value = false), 4000);
    return;
  }
  window.clearTimeout(confirmTimer);
  confirmDelete.value = false;
  try {
    await deleteAllFights();
    message.value = "Fight history deleted.";
  } catch (e) {
    message.value = String(e);
  }
}

async function exportNames() {
  try {
    message.value = `Saved your NPC names and boss marks to ${await exportNpcs()}`;
  } catch (e) {
    message.value = String(e);
  }
}

async function save() {
  message.value = "";
  try {
    await saveSettings(draft.value);
    draft.value = await getSettings();
    message.value = "Saved.";
  } catch (e) {
    message.value = String(e);
  }
}
</script>

<template>
  <form class="settings" @submit.prevent="save">
    <fieldset>
      <legend>Fights</legend>
      <label>
        End a fight after
        <input v-model.number="draft.idle_timeout_s" type="number" min="3" max="120" /> seconds without combat
      </label>
      <label>
        <input v-model="draft.start_paused" type="checkbox" />
        Start with counting paused (press Start or the hotkey when a fight you care about begins)
      </label>
      <label>
        <input v-model="draft.boss_only" type="checkbox" />
        Boss fights only (hits on other NPCs are ignored; also ☆ on the overlay)
      </label>
    </fieldset>

    <fieldset>
      <legend>NPC names</legend>
      <p class="muted">
        Boss and NPC names come from MetaBot.GG (metabot.gg/en/aion-2), read from the AION 2 client.
        Name others from a fight's header (✎) and mark bosses there (★).
      </p>
      <div>
        <button type="button" @click="exportNames">Export my names and boss marks</button>
      </div>
    </fieldset>

    <fieldset>
      <legend>History</legend>
      <label>
        Keep saved fights for
        <input v-model.number="draft.history_days" type="number" min="0" max="3650" /> days (0 = forever)
      </label>
      <div>
        <button type="button" class="danger" :class="{ armed: confirmDelete }" @click="deleteHistory">
          {{ confirmDelete ? "Click again to delete every saved fight" : "Delete all history" }}
        </button>
      </div>
    </fieldset>

    <fieldset>
      <legend>Capture</legend>
      <label>
        <input v-model="draft.record" type="checkbox" />
        Save raw game traffic (for checking numbers; stays on this PC)
      </label>
      <label>
        Network adapter
        <input v-model.trim="draft.device" placeholder="automatic" @change="draft.device = draft.device || null" />
      </label>
    </fieldset>

    <fieldset>
      <legend>Overlay</legend>
      <label>
        <input v-model="draft.start_in_overlay" type="checkbox" />
        Start in overlay mode
      </label>
      <label>
        Opacity
        <input v-model.number="draft.overlay_opacity" type="range" min="0.3" max="1" step="0.05" />
        <span class="num">{{ Math.round(draft.overlay_opacity * 100) }}%</span>
      </label>
      <label>
        Show per player
        <select v-model="draft.overlay_metric">
          <option value="dps">DPS</option>
          <option value="damage">Total damage</option>
        </select>
      </label>
      <label>
        Size
        <input v-model.number="draft.overlay_scale" type="range" min="0.7" max="1.6" step="0.05" />
        <span class="num">{{ Math.round(draft.overlay_scale * 100) }}%</span>
      </label>
    </fieldset>

    <fieldset>
      <legend>Hotkeys</legend>
      <label>Switch overlay / window <input v-model.trim="draft.hotkeys.toggle_view" /></label>
      <label>Lock overlay (click-through) <input v-model.trim="draft.hotkeys.click_through" /></label>
      <label>End current fight <input v-model.trim="draft.hotkeys.reset" /></label>
      <label>Start / pause counting <input v-model.trim="draft.hotkeys.counting" /></label>
      <p class="muted">Format: Ctrl+Shift+M, Alt+F9, …</p>
    </fieldset>

    <div class="actions">
      <button type="submit">Save</button>
      <span class="muted">{{ message }}</span>
    </div>
  </form>
</template>

<style scoped>
.settings {
  max-width: 560px;
  display: grid;
  gap: 12px;
}
fieldset {
  border: 1px solid var(--line);
  border-radius: var(--radius);
  padding: 8px 12px 12px;
  display: grid;
  gap: 8px;
}
legend {
  color: var(--muted);
  padding: 0 4px;
}
label {
  display: flex;
  align-items: center;
  gap: 8px;
}
input[type="number"] {
  width: 64px;
}
label > input:not([type]) {
  flex: 1;
}
p {
  margin: 0;
}
.danger:hover,
.danger.armed {
  border-color: var(--bad);
  color: var(--bad);
}
.actions {
  display: flex;
  gap: 12px;
  align-items: center;
}
</style>
