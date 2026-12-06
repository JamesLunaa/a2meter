<script setup lang="ts">
import { clock, num } from "../format";
import type { DeathRecord } from "../types";

defineProps<{ deaths: DeathRecord[] }>();
</script>

<template>
  <p v-if="!deaths.length" class="muted">No deaths.</p>
  <table v-else>
    <thead>
      <tr>
        <th class="left">Time</th>
        <th class="left">Who</th>
        <th class="left">Killed by</th>
        <th class="left">Last hits taken</th>
      </tr>
    </thead>
    <tbody>
      <tr v-for="d in deaths" :key="`${d.actor}-${d.at_ms}`">
        <td class="left num">{{ clock(d.at_ms) }}</td>
        <td class="left">{{ d.name }}</td>
        <td class="left">{{ d.killer_name ?? "unknown" }}</td>
        <td class="left muted">
          <span v-for="(h, i) in d.last_hits" :key="i">{{ i ? ", " : "" }}{{ h.source_name }} {{ num(h.amount) }}</span>
        </td>
      </tr>
    </tbody>
  </table>
</template>
