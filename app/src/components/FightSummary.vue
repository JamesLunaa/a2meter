<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import { markBoss, nameNpc } from "../backend";
import { dur, num, short } from "../format";
import type { Encounter } from "../types";

// `state` adds a Live/Ended tag (the Live tab shows the last fight once one ends).
// `targetId` (v-model) picks "damage vs" one target; null = all targets.
const props = defineProps<{ fight: Encounter; state?: "live" | "ended"; targetId?: number | null }>();
const emit = defineEmits<{ "update:targetId": [id: number | null] }>();
const target = computed(() => props.fight.targets?.find((t) => t.id === props.targetId) ?? null);
const duration = computed(() => target.value?.duration_s ?? props.fight.duration_s);
const total = computed(() => target.value?.damage ?? props.fight.total_damage);
const partyDps = computed(() => total.value / Math.max(duration.value, 1));
const pickable = computed(() => (props.fight.targets?.length ?? 0) > 1);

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

// marking the main target as a boss (or not); saved fights keep their old flag, so the
// click is remembered here until another fight is shown
const marked = ref<boolean | null>(null);
watch(() => props.fight.id, () => (marked.value = null));
const isBoss = computed(() => marked.value ?? props.fight.main_target_boss ?? false);
async function toggleBoss() {
  if (props.fight.main_target_code == null) return;
  marked.value = !isBoss.value;
  await markBoss(props.fight.main_target_code, marked.value);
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
      <button
        v-if="fight.main_target_code != null"
        class="edit"
        :class="{ boss: isBoss }"
        :title="isBoss
          ? `Counted as a boss (mob code ${fight.main_target_code}); click if it isn't one`
          : `Not counted as a boss (mob code ${fight.main_target_code}); click to mark it as one`"
        @click="toggleBoss"
      >{{ isBoss ? "★" : "☆" }}</button>
    </span>
    <span v-if="fight.pvp" class="tag pvp">PvP</span>
    <label v-if="pickable" class="picker" title="Show damage against all targets or just one">
      <span class="muted">Damage vs</span>
      <select
        :value="targetId ?? ''"
        @change="emit('update:targetId', ($event.target as HTMLSelectElement).value === '' ? null : Number(($event.target as HTMLSelectElement).value))"
      >
        <option value="">All targets</option>
        <option v-for="t in fight.targets" :key="t.id" :value="t.id">{{ t.name }} ({{ short(t.damage) }})</option>
      </select>
    </label>
    <span><span class="muted">Time</span> <span class="num">{{ dur(duration) }}</span></span>
    <span><span class="muted">Total</span> <span class="num">{{ short(total) }}</span></span>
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
.edit.boss {
  color: var(--accent);
}
.rename {
  font-size: 15px;
  width: 260px;
}
.picker {
  display: flex;
  align-items: center;
  gap: 6px;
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
