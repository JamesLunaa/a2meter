<script setup lang="ts">
import { ref, watch } from "vue";
import { getSettings, saveSettings } from "../backend";
import type { Settings } from "../types";

const props = defineProps<{ settings: Settings }>();
const draft = ref<Settings>(structuredClone(props.settings));
const message = ref("");
watch(() => props.settings, (s) => (draft.value = structuredClone(s)));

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
.actions {
  display: flex;
  gap: 12px;
  align-items: center;
}
</style>
