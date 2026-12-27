<script setup>
import AppIcon from '../AppIcon.vue'
import { selectedClipId, selectedClip, selectedMediaClipId, selectedMediaClip, canUndo, canRedo } from '../../stores/editor.js'
import { selectedOverlayId } from '../../stores/overlays.js'

const props = defineProps({ controller: { type: Object, required: true } })
const {
  zoom, rulerTicks, tickSize, tracks, trackVisible, trackLocked, toggleTrackMute,
  selectedTrackId, selectTrack, selectTrackItem, addMediaTrack, removeMediaTrack, toggleMediaTrackFlag,
  onTrimDragStart, playheadPct,
  selectedOverlay, timelineTotal, seekToTime, doSplit, doDelete, addZoomSegment,
  regenerateAutoZooms, doUndo, doRedo, selectClip, selectMediaClip, selectOverlay,
} = props.controller

// 解构得到的是 ref 本身，显式切换值，避免模板内对 const 绑定赋值
function isMediaTrack(track) { return track.kind === 'camera' || track.kind === 'audio' }
function trackIsVisible(track) { return isMediaTrack(track) ? track.visible : trackVisible.value }
function trackIsLocked(track) { return isMediaTrack(track) ? track.locked : trackLocked.value }
function toggleTrackVisible(track) {
  if (isMediaTrack(track)) toggleMediaTrackFlag(track.id, 'visible')
  else trackVisible.value = !trackVisible.value
}
function toggleTrackLocked(track) {
  if (isMediaTrack(track)) toggleMediaTrackFlag(track.id, 'locked')
  else trackLocked.value = !trackLocked.value
}
function onToggleMute(track) {
  if (isMediaTrack(track)) toggleMediaTrackFlag(track.id, 'muted')
  else if (track.kind === 'video') toggleTrackMute()
}
function onClipClick(track, clip) {
  if (trackIsLocked(track)) return
  if (track.kind === 'video') selectClip(clip.id)
  else if (isMediaTrack(track)) selectMediaClip(clip.id)
  else selectOverlay(clip.id)
}

function seek(e) {
  const el = e.currentTarget.querySelector('.timeline-scroll') || e.currentTarget
  const rect = el.getBoundingClientRect()
  const pct = Math.max(0, Math.min(100, ((e.clientX - rect.left) / rect.width) * 100))
  seekToTime((pct / 100) * timelineTotal.value)
}
</script>

<template>
  <div class="timeline">
    <div class="timeline-toolbar">
      <div class="tl-left">
        <button class="icon-btn sm" title="在播放头处分割 (S)" :disabled="!selectedClip && (!selectedMediaClip || !!selectedMediaClip.screenClipId)" @click="doSplit"><AppIcon name="scissors" :size="15" /></button>
        <button class="icon-btn sm" title="删除选中 (Delete)" :disabled="!selectedClip && !selectedMediaClip && !selectedOverlay" @click="doDelete"><AppIcon name="trash" :size="14" /></button>
        <button class="icon-btn sm" title="添加缩放片段（以当前光标为焦点）" @click="addZoomSegment"><AppIcon name="zoomIn" :size="15" /></button>
        <button class="icon-btn sm auto-zoom-tl-btn" title="按鼠标点击位置自动生成缩放片段" @click="regenerateAutoZooms(true)"><AppIcon name="cursorArrow" :size="15" /></button>
        <span class="toolbar-divider"></span>
        <button class="icon-btn sm" title="撤销 (Ctrl+Z)" :disabled="!canUndo" @click="doUndo"><AppIcon name="undo" :size="15" /></button>
        <button class="icon-btn sm" title="重做 (Ctrl+Shift+Z)" :disabled="!canRedo" @click="doRedo"><AppIcon name="redo" :size="15" /></button>
        <span class="tl-hint font-data">S 分割 · Space 播放 · Del 删除 · ←/→ 逐秒</span>
      </div>
      <div class="tl-right">
        <button class="icon-btn sm" @click="zoom = Math.max(50, zoom - 10)"><AppIcon name="minus" :size="15" /></button>
        <input type="range" v-model="zoom" min="50" max="200" class="zoom-range" />
        <button class="icon-btn sm" @click="zoom = Math.min(200, zoom + 10)"><AppIcon name="plus" :size="15" /></button>
        <span class="font-data zoom-label">{{ zoom }}%</span>
      </div>
    </div>

    <div class="timeline-body">
      <div class="track-labels">
        <div class="ruler-spacer font-data">轨道</div>
        <div v-for="t in tracks" :key="t.id" class="track-label" :class="[t.kind, { 'track-selected': selectedTrackId === t.id }]" @click="selectTrackItem(t)">
          <span class="track-color" :style="{ background: `var(--track-${t.kind === 'scene' || t.kind === 'zoom' ? 'effect' : t.kind})` }"></span>
          <span class="track-name">{{ t.name }}</span>
          <span class="track-toggles">
            <button class="mini-toggle" :class="{ on: trackIsVisible(t) }" :title="trackIsVisible(t) ? '隐藏轨道' : '显示轨道'" @click.stop="toggleTrackVisible(t)"><AppIcon name="image" :size="12" /></button>
            <button v-if="t.kind === 'video' || t.kind === 'audio'" class="mini-toggle" :class="{ on: !t.muted }" title="轨道静音/取消" @click.stop="onToggleMute(t)"><AppIcon name="volume" :size="12" /></button>
            <button class="mini-toggle" :class="{ on: trackIsLocked(t) }" :title="trackIsLocked(t) ? '解锁轨道' : '锁定轨道'" @click.stop="toggleTrackLocked(t)"><AppIcon name="editor" :size="12" /></button>
            <button v-if="isMediaTrack(t)" class="mini-toggle on" :title="`添加${t.kind === 'camera' ? '摄像头' : '音频'}轨`" @click.stop="addMediaTrack(t.kind)"><AppIcon name="plus" :size="12" /></button>
            <button v-if="isMediaTrack(t)" class="mini-toggle" :disabled="!t.removable" title="删除此轨（至少保留一条）" @click.stop="removeMediaTrack(t.id)"><AppIcon name="minus" :size="12" /></button>
          </span>
        </div>
      </div>

      <div class="tracks-area" @click="seek">
        <div class="timeline-scroll" :style="{ width: zoom + '%', '--tick': tickSize }">
          <div class="ruler">
            <span v-for="(t, i) in rulerTicks" :key="i" class="ruler-mark font-data" :style="{ left: t.left + '%' }">{{ t.label }}</span>
          </div>
          <div class="tracks-lanes">
            <div v-for="t in tracks" :key="t.id" class="track-lane">
              <div v-for="c in t.clips" :key="c.id" class="clip"
                :class="{ selected: selectedClipId === c.id || selectedMediaClipId === c.id || selectedOverlayId === c.id, 'no-label': c.width < 6 }"
                :style="{ left: c.start + '%', width: c.width + '%', background: c.color, opacity: trackIsVisible(t) ? 1 : 0.25 }"
                @click.stop="onClipClick(t, c)">
                <span class="clip-label">{{ c.label }}</span>
                <template v-if="(t.kind === 'video' || isMediaTrack(t)) && !c.linked && !trackIsLocked(t)">
                  <span class="clip-handle left" title="拖动裁剪入点" @pointerdown.stop.prevent="onTrimDragStart($event, c, 'start')"></span>
                  <span class="clip-handle right" title="拖动裁剪出点" @pointerdown.stop.prevent="onTrimDragStart($event, c, 'end')"></span>
                </template>
              </div>
            </div>
            <div class="playhead" :style="{ left: playheadPct + '%' }">
              <div class="playhead-head"></div>
              <div class="playhead-line"></div>
            </div>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.timeline { height: clamp(200px, 30vh, 280px); flex: 0 0 clamp(200px, 30vh, 280px); background: var(--surface-panel); border-top: 1px solid var(--border-color); display: flex; flex-direction: column; }
.timeline-toolbar { height: 38px; flex: 0 0 38px; display: flex; align-items: center; justify-content: space-between; gap: 8px; padding: 0 12px; border-bottom: 1px solid var(--border-color); overflow: hidden; }
.tl-left, .tl-right { display: flex; align-items: center; gap: 4px; }
.tl-left { min-width: 0; overflow: hidden; }
.tl-right { flex: 0 0 auto; }
.toolbar-divider { flex: 0 0 auto; }
.zoom-range { width: 90px; flex: 0 0 auto; accent-color: var(--color-selected); }
.tl-hint { font-size: 9px; color: var(--text-muted); margin-left: 8px; opacity: .75; min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
/* 窄窗口下先舍弃快捷键提示（纯装饰），避免文字溢出压住工具按钮 */
@media (max-width: 1180px) { .tl-hint { display: none; } }
.timeline-body { flex: 1; display: flex; min-height: 0; overflow: hidden; }
.track-labels { width: clamp(150px, 12vw, 178px); flex: 0 0 clamp(150px, 12vw, 178px); border-right: 1px solid var(--border-color); background: var(--surface-panel-2); overflow: hidden; display: flex; flex-direction: column; }
.ruler-spacer { height: 26px; flex: 0 0 26px; display: flex; align-items: center; padding-left: 10px; font-size: 9px; color: var(--text-muted); border-bottom: 1px solid var(--border-color); }
.track-label { flex: 1 1 0; min-height: 26px; display: flex; align-items: center; gap: 5px; padding: 0 7px; border-bottom: 1px solid var(--border-color); cursor: pointer; }
.track-label.track-selected { background: var(--surface-active); }
.track-label .mini-toggle:disabled { opacity: .18; cursor: not-allowed; }
.track-color { width: 3px; height: 18px; border-radius: 2px; flex: 0 0 auto; }
.track-name { flex: 1; font-size: 10px; color: var(--text-base); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; min-width: 0; }
.track-toggles { display: flex; gap: 1px; flex: 0 0 auto; }
.mini-toggle { width: 16px; height: 18px; display: grid; place-items: center; border-radius: 4px; color: var(--text-muted); opacity: .5; }
.mini-toggle.on { opacity: 1; color: var(--color-primary); }
.tracks-area { flex: 1; position: relative; overflow: auto; cursor: crosshair; background: var(--surface-inset); display: flex; flex-direction: column; }
.timeline-scroll { min-width: 100%; height: 100%; display: flex; flex-direction: column; }
.ruler { height: 26px; flex: 0 0 26px; position: relative; border-bottom: 1px solid var(--border-color); background: var(--surface-panel-2); }
.ruler-mark { position: absolute; top: 6px; font-size: 9px; color: var(--text-muted); transform: translateX(-50%); }
.ruler-mark::after { content: ''; position: absolute; left: 50%; top: 14px; width: 1px; height: 6px; background: var(--border-strong); }
.tracks-lanes { position: relative; flex: 1 1 auto; display: flex; flex-direction: column; min-height: 0; }
.track-lane { position: relative; flex: 1 1 0; min-height: 26px; border-bottom: 1px solid var(--border-color); background-image: linear-gradient(90deg, var(--grid-line) 1px, transparent 1px); background-size: var(--tick, 12.5%) 100%; }
.clip { position: absolute; top: 3px; bottom: 3px; height: auto; border-radius: 4px; display: flex; align-items: center; padding: 0 8px; overflow: hidden; color: rgba(255,255,255,.95); cursor: pointer; border: 1.5px solid transparent; transition: box-shadow var(--transition); }
.clip.selected { border-color: #fff; box-shadow: 0 0 0 2px var(--color-selected), var(--shadow-panel); z-index: 3; }
.clip-label { font-size: 10px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; min-width: 0; text-shadow: 0 1px 2px rgba(0,0,0,.3); }
/* 片段过窄时不画标签，避免相邻块的文字挤在一起 */
.clip.no-label .clip-label { display: none; }
.clip.no-label { padding: 0 3px; }
.clip-handle { position: absolute; top: 0; width: 8px; height: 100%; background: rgba(255,255,255,.35); cursor: ew-resize; z-index: 4; transition: background var(--transition); }
.clip-handle:hover { background: #fff; }
.clip-handle.left { left: 0; border-radius: 4px 0 0 4px; } .clip-handle.right { right: 0; border-radius: 0 4px 4px 0; }
.playhead { position: absolute; top: 0; bottom: 0; width: 0; z-index: 5; pointer-events: none; }
.playhead-head { width: 12px; height: 12px; background: var(--playhead-color); clip-path: polygon(0 0,100% 0,50% 100%); transform: translateX(-50%); }
.playhead-line { width: 2px; height: calc(100% - 12px); background: var(--playhead-color); transform: translateX(-1px); }
.auto-zoom-tl-btn { color: var(--color-primary); }
</style>
