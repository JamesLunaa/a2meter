<script setup lang="ts">
import { computed, nextTick, ref } from "vue";
import { nameNpc } from "../backend";
import { dur, num, short } from "../format";
import type { Encounter } from "../types";

// `state` adds a Live/Ended tag (the Live tab shows the last fight once one ends).
const props = defineProps<{ fight: Encounter; state?: "live" | "ended" }>();
const partyDps = computed(() => props.fight.total_damage / Math.max(props.fight.duration_s, 1));

// naming an NPC target (by mob code); applies to live fights and saved history
const editing = ref(false);
const draft = ref("");
const input = ref<HTMLInputElement | null>(null);
async function startRename() {
  draft.value = props.fight.main_target?.startsWith("NPC ") ? "" : (props.fight.main_target ?? "");
  editing.value = true;
  await nextTick();
  input.value?.focus();
}
async function saveName() {
  if (!editing.value || props.fight.main_target_code == null) return;
  editing.value = false;
  await nameNpc(props.fight.main_target_code, draft.value);
}
</script>

<template>
  <div class="summary">
    <span v-if="state" class="tag" :class="{ on: state === 'live' }">{{ state === "live" ? "● Live" : "Ended" }}</span>
    <input
      v-if="editing"
      ref="input"
      v-model="draft"
      class="rename"
      placeholder="Name this NPC (empty = reset)"
      maxlength="64"
      @keydown.enter="saveName"
      @keydown.esc="editing = false"
      @blur="saveName"
    />
    <span v-else class="target">
      {{ fight.main_target ?? "Unknown target" }}
      <button
        v-if="fight.main_target_code != null"
        class="edit"
        :title="`Name this NPC (mob code ${fight.main_target_code}); applies to all its fights`"
        @click="startRename"
      >✎</button>
    </span>
    <span v-if="fight.pvp" class="tag pvp">PvP</span>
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
.tag {
  align-self: center;
  padding: 1px 8px;
  border: 1px solid var(--line);
  border-radius: 999px;
  font-size: 12px;
  color: var(--muted);
}
.edit {
  margin-left: 4px;
  padding: 0 6px;
  font-size: 12px;
  border-color: transparent;
  background: none;
  color: var(--muted);
}
.edit:hover {
  color: var(--text);
}
.rename {
  font-size: 15px;
  width: 260px;
}
.tag.pvp {
  border-color: var(--bad);
  color: var(--bad);
}
.tag.on {
  border-color: var(--good);
  color: var(--good);
}
</style>
