<script setup>
import { computed, ref, onBeforeUnmount } from 'vue'
import AppIcon from '../AppIcon.vue'
import { totalDurationLabel } from '../../stores/editor.js'
import { annotations, selectedOverlayId } from '../../stores/overlays.js'

const props = defineProps({ controller: { type: Object, required: true } })
const {
  previewScale, previewCanvas, videoEl, cursorCanvas, playing, previewSrc, currentTime,
  timeDisplay, canvasW, canvasH, sceneBackdropStyle, sceneScreenStyle,
  zoomPreviewStyle, onLoadedMetadata, togglePlay, onVideoPlay, onVideoPause,
  onVideoEnd, onVideoTime, seekToTime, seekBy, toggleFullscreen,
  previewFullscreen, controlsVisible, canvasStyle,
  audioMediaClips, activeCameraClips, setMediaElement,
  selectedMediaClipId, selectMediaClip, updateMediaClip,
} = props.controller

/** 正在拖动的摄像头片段：记录抓取偏移与当前中心点（相对画面 0-1） */
const cameraDrag = ref(null)

function onCameraPointerDown(event, clip) {
  if (event.button !== 0) return
  event.stopPropagation()
  event.preventDefault()
  selectMediaClip(clip.id)
  const el = event.currentTarget
  const stage = el.closest('.scene-screen')
  if (!stage) return
  const rect = el.getBoundingClientRect()
  const area = stage.getBoundingClientRect()
  if (!area.width || !area.height) return
  cameraDrag.value = {
    id: clip.id,
    grabX: (event.clientX - (rect.left + rect.width / 2)) / area.width,
    grabY: (event.clientY - (rect.top + rect.height / 2)) / area.height,
    cx: (rect.left + rect.width / 2 - area.left) / area.width,
    cy: (rect.top + rect.height / 2 - area.top) / area.height,
    area: { left: area.left, top: area.top, width: area.width, height: area.height },
  }
  el.setPointerCapture?.(event.pointerId)
}

function onCameraPointerMove(event) {
  const d = cameraDrag.value
  if (!d) return
  const { area } = d
  cameraDrag.value = {
    ...d,
    cx: (event.clientX - area.left) / area.width - d.grabX,
    cy: (event.clientY - area.top) / area.height - d.grabY,
  }
}

/** 松开后吸附到最近的九宫格锚点（与悬浮预览、导出合成保持一致） */
function onCameraPointerUp() {
  const d = cameraDrag.value
  if (!d) return
  cameraDrag.value = null
  const cx = Math.min(1, Math.max(0, d.cx))
  const cy = Math.min(1, Math.max(0, d.cy))
  const column = cx < 1 / 3 ? 'Left' : cx > 2 / 3 ? 'Right' : 'Center'
  const row = cy < 1 / 3 ? 'top' : cy > 2 / 3 ? 'bottom' : 'middle'
  updateMediaClip(d.id, { position: `${row}${column}` })
}

function cameraStyle(clip) {
  const style = {
    height: `${Math.min(72, 28 * (Number(clip.scale) || 1))}%`,
    borderRadius: clip.shape === 'circle' ? '50%' : clip.shape === 'rect' ? '0' : '14%',
  }
  const d = cameraDrag.value
  if (d && d.id === clip.id) {
    // 拖动中跟随指针中心，松开后再吸附到九宫格
    style.left = `${d.cx * 100}%`
    style.top = `${d.cy * 100}%`
    style.right = 'auto'
    style.bottom = 'auto'
    style.transform = 'translate(-50%, -50%)'
    style.zIndex = 9
    return style
  }
  const position = clip.position || 'bottomRight'
  if (position.startsWith('top')) style.top = '5%'
  else if (position.startsWith('bottom')) style.bottom = '5%'
  else { style.top = '50%'; style.transform = 'translateY(-50%)' }
  if (position.endsWith('Left')) style.left = '3%'
  else if (position.endsWith('Right')) style.right = '3%'
  else {
    style.left = '50%'
    style.transform = style.transform ? 'translate(-50%, -50%)' : 'translateX(-50%)'
  }
  return style
}
// 全屏且控制条已自动隐藏时，画面区域一起隐藏鼠标指针
const uiIdle = computed(() => previewFullscreen.value && !controlsVisible.value)

/** 当前时间点生效的遮挡标注：用 backdrop-filter 真正模糊底层画面 */
const visibleBlurAnnotations = computed(() => annotations.value.filter((ann) => (
  ann.type === 'blur' && currentTime.value >= ann.start && currentTime.value <= ann.end
)))

function blurMaskStyle(ann) {
  const strength = Number(ann.blurStrength) || 12
  const style = {
    left: `${(ann.x - ann.w / 2) * 100}%`,
    top: `${(ann.y - ann.h / 2) * 100}%`,
    width: `${ann.w * 100}%`,
    height: `${ann.h * 100}%`,
  }
  if (ann.maskStyle === 'solid') style.background = 'rgba(12, 16, 24, 0.97)'
  else if (ann.maskStyle === 'pixelate') style.backdropFilter = `blur(${strength * 0.6}px) contrast(1.6)`
  else style.backdropFilter = `blur(${strength}px)`
  return style
}

// 双击控制条空白处退出预览（点到按钮时不触发，避免和单击操作冲突）
function onControlsDblClick(event) {
  if (!previewFullscreen.value) return
  if (event.target.closest('button')) return
  toggleFullscreen()
}

// 单击画面播放/暂停，双击画面进出预览；用延时区分，避免双击时先触发一次播放
let stageClickTimer = 0
function onStageClick() {
  clearTimeout(stageClickTimer)
  stageClickTimer = setTimeout(() => { togglePlay() }, 220)
}
function onStageDblClick() {
  clearTimeout(stageClickTimer)
  toggleFullscreen()
}
onBeforeUnmount(() => clearTimeout(stageClickTimer))
</script>

<template>
  <section class="center-stage" :class="{ 'ui-idle': uiIdle }">
    <div class="stage-canvas">
      <div class="canvas-video" :style="canvasStyle" :class="{ 'hide-ui': uiIdle }">
        <div class="video-scene" @click="onStageClick" @dblclick="onStageDblClick">
          <div class="scene-backdrop" :style="sceneBackdropStyle"></div>
          <div class="scene-tint"></div>
          <div class="scene-frame">
            <div class="scene-screen" :style="sceneScreenStyle">
              <div class="zoom-stage" :style="zoomPreviewStyle">
                <video v-if="previewSrc" ref="videoEl" class="video-real" :src="previewSrc" :muted="true" playsinline preload="auto"
                  @loadedmetadata="onLoadedMetadata" @play="onVideoPlay" @pause="onVideoPause"
                  @ended="onVideoEnd" @timeupdate="onVideoTime"></video>
                <div v-if="!previewSrc" class="video-empty">
                  <AppIcon name="video" :size="30" />
                  <span>时间轴为空 · 从左侧素材库添加片段</span>
                </div>
              </div>
              <video v-for="clip in activeCameraClips" :key="clip.id" :ref="(el) => setMediaElement(clip.id, el)"
                class="camera-preview"
                :class="[`shape-${clip.shape || 'round'}`, { selected: selectedMediaClipId === clip.id, dragging: cameraDrag && cameraDrag.id === clip.id }]"
                :style="cameraStyle(clip)"
                draggable="false"
                @pointerdown="onCameraPointerDown($event, clip)"
                @pointermove="onCameraPointerMove"
                @pointerup="onCameraPointerUp"
                @pointercancel="onCameraPointerUp"
                @click.stop
                :src="clip.videoUrl" muted playsinline preload="auto"></video>
              <canvas v-if="previewSrc" ref="cursorCanvas" class="cursor-overlay-canvas" :width="canvasW" :height="canvasH"></canvas>
            </div>
          </div>
          <div
            v-for="ann in visibleBlurAnnotations"
            :key="ann.id"
            class="blur-mask"
            :class="{ selected: selectedOverlayId === ann.id }"
            :style="blurMaskStyle(ann)"
          ></div>
          <canvas v-if="previewSrc" ref="previewCanvas" class="video-overlay-canvas" width="1280" height="720"></canvas>
          <button v-if="!previewFullscreen" class="scene-fs" title="全屏预览" @click.stop="toggleFullscreen"><AppIcon name="monitor" :size="14" /></button>
        </div>
      </div>
    </div>
    <audio v-for="clip in audioMediaClips" :key="clip.id" :ref="(el) => setMediaElement(clip.id, el)"
      :src="clip.videoUrl" preload="auto"></audio>
    <div class="stage-controls" :class="{ 'auto-hidden': uiIdle }" @dblclick="onControlsDblClick">
      <div class="sc-zone sc-left">
        <button class="icon-btn" title="回到开头" @click="seekToTime(0)"><AppIcon name="stop" :size="14" /></button>
        <span class="timecode font-data">{{ timeDisplay }}</span>
        <span class="timecode-total font-data">/ {{ totalDurationLabel }}</span>
      </div>
      <div class="sc-zone sc-center">
        <button class="icon-btn sc-skip" title="后退 5 秒" @click="seekBy(-5)"><AppIcon name="undo" :size="18" /></button>
        <button class="play-btn" @click="togglePlay" :disabled="!previewSrc">
          <AppIcon :name="playing ? 'pause' : 'play'" :size="18" />
        </button>
        <button class="icon-btn sc-skip" title="前进 5 秒" @click="seekBy(5)"><AppIcon name="redo" :size="18" /></button>
      </div>
      <div class="sc-zone sc-right">
        <template v-if="!previewFullscreen">
          <button class="icon-btn sm" title="缩小预览" @click="previewScale = Math.max(50, previewScale - 10)"><AppIcon name="zoomIn" :size="16" style="transform:rotate(180deg)" /></button>
          <span class="font-data zoom-label">{{ previewScale }}%</span>
          <button class="icon-btn sm" title="放大预览" @click="previewScale = Math.min(200, previewScale + 10)"><AppIcon name="zoomIn" :size="16" /></button>
        </template>
        <button v-else class="icon-btn" title="退出预览 (Esc / 双击控制条)" @click="toggleFullscreen"><AppIcon name="window" :size="18" /></button>
      </div>
    </div>
  </section>
</template>

<style scoped>
.center-stage { display: flex; flex-direction: column; min-width: 0; min-height: 0; overflow: hidden; background: var(--surface-app); }
.stage-canvas { flex: 1; display: grid; place-items: center; padding: clamp(12px, 1.4vw, 20px); min-height: 0; }
.canvas-video { position: relative; aspect-ratio: 16/9; background: #0e1524; border-radius: 0; overflow: hidden; box-shadow: 0 12px 40px rgba(0,0,0,.35); }
.video-scene { position: absolute; inset: 0; background: linear-gradient(140deg,#182544,#0e1524); display: flex; align-items: center; justify-content: center; }
.video-real { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; background: #0e1524; }
.video-overlay-canvas { position: absolute; inset: 0; width: 100%; height: 100%; pointer-events: none; z-index: 7; }
/* 真隐私遮挡：模糊/纯色覆盖底层画面，而不是半透明灰块 */
.blur-mask { position: absolute; z-index: 2; border-radius: 8px; pointer-events: none; }
.blur-mask.selected { outline: 2px solid var(--color-primary, #4a7fd4); outline-offset: 2px; }
.video-empty { position: absolute; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px; color: #8494b0; font-size: 12px; }
.scene-screen { position: absolute; overflow: hidden; background: linear-gradient(180deg, #eef1f6, #dde3ec); }
.scene-fs { position: absolute; top: 8px; right: 8px; z-index: 12; width: 26px; height: 26px; border-radius: 6px; background: rgba(10,16,28,.42); color: #fff; display: grid; place-items: center; opacity: .85; transition: opacity var(--transition), background var(--transition); }
.scene-fs:hover { opacity: 1; background: rgba(10,16,28,.6); }
.stage-controls { height: 46px; flex: 0 0 46px; display: grid; grid-template-columns: 1fr auto 1fr; align-items: center; gap: 10px; padding: 0 16px; background: var(--color-bg); border-top: 1px solid var(--border-color); overflow: hidden; }
.sc-zone { display: flex; align-items: center; gap: 8px; min-width: 0; }
.sc-left { justify-content: flex-start; }
.sc-center { justify-content: center; }
.sc-right { justify-content: flex-end; }
.zoom-label { flex: 0 0 auto; }

/* 全屏预览：预览区铺满整屏，控制条浮在画面之上（不占画面高度） */
.center-stage:fullscreen { background: #0b0f18; position: relative; }
.center-stage:fullscreen .stage-canvas { padding: 0; }
.center-stage:fullscreen .stage-controls {
  position: absolute; left: 0; right: 0; bottom: 0; z-index: 20;
  height: 76px; padding: 0 28px;
  background: linear-gradient(180deg, rgba(6, 10, 18, 0), rgba(6, 10, 18, .78) 55%);
  border-top: none; backdrop-filter: blur(6px);
}
.center-stage:fullscreen .play-btn { width: 46px; height: 46px; }
.center-stage:fullscreen .play-btn svg { width: 22px; height: 22px; }
.center-stage:fullscreen .icon-btn { width: 36px; height: 36px; }
.center-stage:fullscreen .sc-skip svg { width: 20px; height: 20px; }
.center-stage:fullscreen .sc-zone { gap: 12px; }
.center-stage:fullscreen .timecode { font-size: 18px; margin-left: 6px; color: #eaf0fb; }
.center-stage:fullscreen .timecode-total { font-size: 13px; color: #93a2bb; }
.center-stage:fullscreen .sc-right .icon-btn { color: #cdd7e8; }
.center-stage:fullscreen .sc-right .icon-btn:hover { background: rgba(255, 255, 255, .12); color: #fff; }
.center-stage:fullscreen .sc-right .zoom-label { color: #93a2bb; }

/* 鼠标静止后控制条与全屏按钮淡出，指针一并隐藏；移动即恢复 */
.center-stage.ui-idle { cursor: none; }
.canvas-video.hide-ui .scene-fs { opacity: 0; pointer-events: none; }
.stage-controls { transition: opacity 220ms ease, transform 220ms ease; }
.stage-controls.auto-hidden { opacity: 0; transform: translateY(8px); pointer-events: none; }
.play-btn { width: 32px; height: 32px; border-radius: 50%; display: grid; place-items: center; background: var(--color-primary); color: var(--text-on-primary); }
.play-btn:hover { background: var(--color-selected); }
.play-btn:disabled { opacity: .4; cursor: not-allowed; }
.timecode { font-size: 16px; color: var(--text-strong); margin-left: 6px; }
.timecode-total { font-size: 12px; color: var(--text-muted); }
.scene-backdrop { position: absolute; inset: -6%; background-size: cover; background-position: center; transition: background 200ms ease, filter 200ms ease, clip-path 200ms ease; }
.scene-tint { position: absolute; inset: 0; background: linear-gradient(180deg, rgba(8,14,26,.14), rgba(8,14,26,.46)); pointer-events: none; }
.scene-frame { position: absolute; inset: 0; transition: padding 200ms ease; }
.anim-fade { animation: capFade 2.4s ease-in-out infinite; }
.anim-rise { animation: capRise 2.4s ease-in-out infinite; }
.anim-pop { animation: capPop 2.4s ease-in-out infinite; }
@keyframes capFade { 0%,100% { opacity: .45; } 50% { opacity: 1; } }
@keyframes capRise { 0%,100% { transform: translate(-50%, 8px); opacity: .5; } 50% { transform: translate(-50%, 0); opacity: 1; } }
@keyframes capPop { 0%,100% { transform: translate(-50%, 0) scale(.94); opacity: .6; } 50% { transform: translate(-50%, 0) scale(1); opacity: 1; } }
.zoom-stage { position: absolute; inset: 0; transform-origin: 0 0; will-change: transform; background: #0e1524; }
.camera-preview { position: absolute; width: auto; max-width: 46%; object-fit: cover; overflow: hidden; pointer-events: auto; cursor: grab; touch-action: none; background: #111; z-index: 4; }
.camera-preview:hover { outline: 1px dashed rgba(255, 255, 255, 0.45); outline-offset: 2px; }
.camera-preview.selected { outline: 2px solid var(--color-primary, #4a7fd4); outline-offset: 2px; }
.camera-preview.dragging { cursor: grabbing; opacity: 0.92; }
.camera-preview.shape-circle { aspect-ratio: 1; }
.cursor-overlay-canvas { position: absolute; inset: 0; width: 100%; height: 100%; pointer-events: none; z-index: 5; }
</style>
