<script setup>
import AppIcon from '../AppIcon.vue'
import { ASSET_KINDS, fmtDuration } from '../../stores/assets.js'

defineProps({
  projectAssets: { type: Array, required: true },
  selectedClipId: { type: String, default: null },
})
const emit = defineEmits(['open-library', 'select', 'remove'])
</script>

<template>
  <div class="left-content no-pad">
    <div class="left-head">
      <span class="font-data">素材库 · {{ projectAssets.length }} 已引用</span>
      <button class="icon-btn sm" title="从素材集添加素材" @click="emit('open-library')"><AppIcon name="plus" :size="15" /></button>
    </div>
    <div v-if="projectAssets.length" class="proj-assets">
      <div v-for="a in projectAssets" :key="a.id" class="asset-item" :class="{ selected: selectedClipId === a.id }" @click="emit('select', a.id)">
        <span class="asset-thumb" :class="a.kind">
          <img v-if="a.thumb" :src="a.thumb" class="asset-thumb-img" alt="" @error="$event.target.style.display = 'none'" />
          <AppIcon v-else :name="ASSET_KINDS[a.kind]?.icon || 'video'" :size="16" />
        </span>
        <span class="asset-info">
          <span class="asset-name ellipsis">{{ a.name }}</span>
          <span class="asset-meta font-data ellipsis">{{ fmtDuration(a.duration) }}</span>
        </span>
        <span class="asset-ref font-data" :title="`被引用 ${a.refCount || 1} 处`">&times;{{ a.refCount || 1 }}</span>
        <button class="asset-del" title="移除片段" @click.stop="emit('remove', a)"><AppIcon name="trash" :size="13" /></button>
      </div>
    </div>
    <div v-else class="proj-empty">
      <span>本项目尚未引用素材</span>
      <em class="font-data">NO ASSET REFERENCED</em>
    </div>
  </div>
</template>

<style scoped>
.proj-assets { flex: 1; overflow-y: auto; padding: 0 10px; display: flex; flex-direction: column; gap: 5px; min-height: 0; }
.asset-item { display: flex; align-items: center; gap: 9px; padding: 6px; border-radius: 6px; cursor: grab; transition: background var(--transition); min-width: 0; overflow: hidden; }
.asset-item:hover { background: var(--surface-hover); }
.asset-item.selected { background: var(--surface-active); }
.asset-thumb { width: 34px; height: 30px; border-radius: 5px; display: grid; place-items: center; flex: 0 0 auto; color: #fff; background: var(--track-video); overflow: hidden; position: relative; }
.asset-thumb-img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
.asset-info { display: flex; flex-direction: column; min-width: 0; flex: 1; overflow: hidden; }
.asset-name { font-size: 11px; color: var(--text-strong); }
.asset-meta { font-size: 9px; color: var(--text-muted); }
.asset-ref { font-size: 9px; color: var(--color-primary); flex: 0 0 auto; background: color-mix(in srgb, var(--color-primary) 12%, transparent); padding: 1px 5px; border-radius: 999px; }
</style>
