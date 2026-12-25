<script setup>
import { ref, computed } from 'vue'
import AppIcon from '../AppIcon.vue'
import { captions, selectedOverlayId, addCaption, removeOverlay } from '../../stores/overlays.js'
import { parseSubtitle, exportSubtitles } from '../../composables/editor/subtitles.js'

const props = defineProps({
  currentTime: { type: Number, required: true },
  totalDuration: { type: Number, required: true },
})
const emit = defineEmits(['select'])
const captionFileInput = ref(null)
const captionItems = computed(() => captions.value)

function createCaption() {
  const start = Math.min(props.currentTime, Math.max(0, props.totalDuration - 0.1))
  const c = addCaption({ start, end: Math.min(props.totalDuration || start + 2, start + 2) })
  emit('select', c.id)
  return c
}
function addCaptionAfter(id) {
  const i = captions.value.findIndex((c) => c.id === id)
  if (i < 0) return
  const cur = captions.value[i]
  const next = captions.value[i + 1]
  const start = next ? (cur.start + next.start) / 2 : cur.end + 0.5
  const end = next ? Math.min(next.start - 0.1, start + 2) : start + 2
  const c = addCaption({ text: '新字幕', start, end: Math.max(start + 0.5, end) })
  emit('select', c.id)
}
function deleteCaption(id) { removeOverlay(id) }
async function importCaptions(event) {
  const file = event.target.files?.[0]
  if (!file) return
  const text = await file.text()
  for (const cue of parseSubtitle(text)) {
    addCaption({ text: cue.text, start: cue.start, end: cue.end })
  }
  event.target.value = ''
}
</script>

<template>
  <div class="left-content caption-panel">
    <div class="scene-sticky-top">
      <div class="scene-head-row">
        <span class="scene-title">字幕 · {{ captionItems.length }}</span>
        <button class="caption-import-btn" title="批量导入字幕 (SRT/VTT/TXT)" @click="captionFileInput.click()"><AppIcon name="import" :size="20" /></button>
      </div>
    </div>
    <div class="caption-scroll-body">
      <div class="caption-list">
        <div v-for="(c, i) in captionItems" :key="c.id" class="caption-item" :class="{ active: selectedOverlayId === c.id }" @click="emit('select', c.id)">
          <span class="caption-index font-data">{{ String(i + 1).padStart(2, '0') }}</span>
          <input class="caption-text" :value="c.text" @input="c.text = $event.target.value" @click.stop />
          <button class="caption-ins" title="在这条下面插入字幕" @click.stop="addCaptionAfter(c.id)"><AppIcon name="plus" :size="12" /></button>
          <button class="caption-del" title="删除" @click.stop="deleteCaption(c.id)"><AppIcon name="trash" :size="13" /></button>
        </div>
      </div>
      <div v-if="!captionItems.length" class="proj-empty">
        <span>暂无字幕</span>
        <em class="font-data">NO CAPTION</em>
        <button class="caption-add" @click="createCaption"><AppIcon name="plus" :size="13" /> 新增字幕</button>
      </div>
      <div class="caption-extra">
        <button class="tool-file" @click="createCaption"><AppIcon name="plus" :size="12" /> 新增</button>
        <button class="tool-file" :disabled="!captions.length" @click="exportSubtitles('srt', captions)">导出 SRT</button>
        <button class="tool-file" :disabled="!captions.length" @click="exportSubtitles('vtt', captions)">导出 VTT</button>
      </div>
      <input ref="captionFileInput" type="file" accept=".txt,.srt,.vtt" class="hidden-file" @change="importCaptions" />
    </div>
  </div>
</template>

<style scoped>
.caption-panel { padding: 0; gap: 0; overflow: hidden; }
.caption-panel .scene-sticky-top { padding: 8px 12px 6px; }
.caption-panel .scene-head-row { padding: 0; }
.caption-scroll-body { flex: 1 1 auto; min-height: 0; overflow-y: auto; padding: 6px 12px 10px; }
.caption-extra { display: flex; gap: 5px; padding: 8px 0 2px; }
.caption-extra .tool-file { flex: 1; }
.caption-add { padding: 7px 14px; border-radius: var(--radius-sm); border: 1.5px solid var(--color-indicator); background: var(--surface-hover); color: var(--color-primary); font-size: 10px; }
.caption-import-btn { display: flex; align-items: center; justify-content: center; gap: 4px; padding: 4px 8px; font-size: 10px; }
.caption-import-btn:hover { color: var(--color-primary); }
.caption-list { display: flex; flex-direction: column; gap: 4px; flex: 0 0 auto; }
.caption-item { display: flex; align-items: center; gap: 4px; padding: 3px 4px; border-radius: var(--radius-sm); background: var(--surface-panel-2); border: 1.5px solid transparent; }
.caption-item.active { border-color: var(--color-selected); background: var(--surface-hover); }
.caption-index { font-size: 9px; color: var(--text-muted); flex: 0 0 auto; user-select: none; -webkit-user-select: none; }
.caption-text { flex: 1; min-width: 0; height: 22px; padding: 2px 4px; border-radius: 4px; border: 1px solid var(--border-color); background: var(--surface-panel); color: var(--text-base); font-size: 10px; line-height: 18px; user-select: none; -webkit-user-select: none; }
.caption-ins, .caption-del { color: var(--text-muted); flex: 0 0 auto; display: grid; place-items: center; }
.caption-ins:hover { color: var(--color-primary); }
.caption-del:hover { color: var(--color-danger); }
</style>
