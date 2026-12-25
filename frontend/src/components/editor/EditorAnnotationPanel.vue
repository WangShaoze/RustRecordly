<script setup>
import AppIcon from '../AppIcon.vue'
import { annotations, selectedOverlayId, addAnnotation, removeOverlay } from '../../stores/overlays.js'

const props = defineProps({
  currentTime: { type: Number, required: true },
  totalDuration: { type: Number, required: true },
})
const emit = defineEmits(['select'])
function createAnnotation(type) {
  const start = Math.min(props.currentTime, Math.max(0, props.totalDuration - 0.1))
  const a = addAnnotation({ type, start, end: Math.min(props.totalDuration || start + 3, start + 3) })
  emit('select', a.id)
}
</script>

<template>
  <div class="left-content no-pad">
    <div class="left-head"><span class="font-data">标注 · {{ annotations.length }} 个</span></div>
    <div class="annotation-tools">
      <button class="anno-btn" @click="createAnnotation('text')" title="文字标注"><AppIcon name="text" :size="15" /><span>文字</span></button>
      <button class="anno-btn" @click="createAnnotation('arrow')" title="箭头标注"><AppIcon name="export" :size="15" /><span>箭头</span></button>
      <button class="anno-btn" @click="createAnnotation('image')" title="图片标注"><AppIcon name="image" :size="15" /><span>图片</span></button>
      <button class="anno-btn" @click="createAnnotation('blur')" title="遮挡标注"><AppIcon name="effects" :size="15" /><span>遮挡</span></button>
    </div>
    <div class="overlay-list">
      <div v-for="ann in annotations" :key="ann.id" class="overlay-item" :class="{ selected: selectedOverlayId === ann.id }" @click="emit('select', ann.id)">
        <span class="ov-icon"><AppIcon :name="ann.type === 'text' ? 'text' : ann.type === 'arrow' ? 'export' : ann.type === 'image' ? 'image' : 'effects'" :size="14" /></span>
        <span class="ov-body">
          <span class="ov-title ellipsis">{{ ann.type === 'text' ? ann.text : ({arrow:'箭头',image:'图片',blur:'遮挡'}[ann.type]) }}</span>
          <span class="ov-meta font-data">{{ ann.start.toFixed(1) }}s – {{ ann.end.toFixed(1) }}s</span>
        </span>
        <button class="asset-del" @click.stop="removeOverlay(ann.id)"><AppIcon name="trash" :size="13" /></button>
      </div>
      <div v-if="!annotations.length" class="proj-empty"><span>还没有标注</span><em class="font-data">点击上方按钮添加标注</em></div>
    </div>
    <div class="ov-note font-data">选中标注后在右侧属性面板调整位置、颜色、时长</div>
  </div>
</template>

<style scoped>
.annotation-tools { display: flex; flex-wrap: wrap; gap: 5px; padding: 8px 10px; border-bottom: 1px solid var(--border-color); }
.anno-btn { flex: 1 1 40%; display: flex; align-items: center; justify-content: center; gap: 5px; padding: 7px 4px; border-radius: 6px; border: 1px solid var(--border-color); background: var(--surface-panel-2); color: var(--text-base); font-size: 10px; transition: all var(--transition); }
.anno-btn:hover { border-color: var(--color-indicator); color: var(--color-primary); background: var(--surface-hover); }
.overlay-list { flex: 1; overflow-y: auto; padding: 6px 8px; display: flex; flex-direction: column; gap: 4px; min-height: 0; }
.overlay-item { display: flex; align-items: center; gap: 8px; padding: 7px 6px; border-radius: 6px; cursor: pointer; transition: background var(--transition); }
.overlay-item:hover { background: var(--surface-hover); }
.overlay-item.selected { background: var(--surface-active); }
.ov-icon { width: 26px; height: 26px; border-radius: 5px; display: grid; place-items: center; flex: 0 0 auto; background: color-mix(in srgb, var(--color-primary) 16%, transparent); color: var(--color-primary); }
.ov-body { flex: 1; min-width: 0; display: flex; flex-direction: column; }
.ov-title { font-size: 11px; color: var(--text-strong); }
.ov-meta { font-size: 9px; color: var(--text-muted); }
.ov-note { padding: 8px 10px; font-size: 8px; color: var(--text-muted); line-height: 1.5; border-top: 1px solid var(--border-color); }
</style>
