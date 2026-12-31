<script setup>
import { computed, ref, onBeforeUnmount } from 'vue'
import AppIcon from '../AppIcon.vue'
import { totalDurationLabel, cameraShadowStrength, cameraSoftBlur } from '../../stores/editor.js'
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

/** 正在拖动的摄像头片段：记录抓取偏移与当前中心点（画布 0-1 坐标） */
const cameraDrag = ref(null)

/** 录屏内框占整幅画布的比例，用于在“整幅场景”和“录屏内框”两套坐标间换算 */
const screenFrame = computed(() => {
  const style = sceneScreenStyle.value || {}
  const top = parseFloat(style.top) || 0
  const right = parseFloat(style.right) || 0
  const bottom = parseFloat(style.bottom) || 0
  const left = parseFloat(style.left) || 0
  return {
    left: left / 100,
    top: top / 100,
    width: Math.max(0.01, (100 - left - right) / 100),
    height: Math.max(0.01, (100 - top - bottom) / 100),
  }
})

const cameraLayerCameras = computed(() =>
  activeCameraClips.value.filter((clip) => !clip.followZoom && clip.frameStyle !== 'hidden'))
const cameraZoomCameras = computed(() =>
  activeCameraClips.value.filter((clip) => !!clip.followZoom && clip.frameStyle !== 'hidden'))

/** 画布坐标 → 摄像头所在图层的 0-1 坐标（跟随缩放时换算到录屏内框） */
function toCameraLayer(clip, value, axis) {
  if (!clip.followZoom) return value
  const frame = screenFrame.value
  const start = axis === 'x' ? frame.left : frame.top
  const size = axis === 'x' ? frame.width : frame.height
  return (value - start) / size
}

function fromCameraLayer(clip, value, axis) {
  if (!clip.followZoom) return value
  const frame = screenFrame.value
  const start = axis === 'x' ? frame.left : frame.top
  const size = axis === 'x' ? frame.width : frame.height
  return start + value * size
}

/** 画布上的长度比例 → 图层内的长度比例（长度不含起点偏移） */
function sizeToCameraLayer(clip, value, axis) {
  if (!clip.followZoom) return value
  const frame = screenFrame.value
  return value / (axis === 'x' ? frame.width : frame.height)
}

function hasFreeCenter(clip) {
  return Number.isFinite(clip.x) && Number.isFinite(clip.y)
}

function nearestAnchor(x, y) {
  const column = x < 1 / 3 ? 'Left' : x > 2 / 3 ? 'Right' : 'Center'
  const row = y < 1 / 3 ? 'top' : y > 2 / 3 ? 'bottom' : 'middle'
  return `${row}${column}`
}

function onCameraPointerDown(event, clip) {
  if (event.button !== 0) return
  event.stopPropagation()
  event.preventDefault()
  selectMediaClip(clip.id)
  const el = event.currentTarget
  const layer = el.parentElement
  if (!layer) return
  const rect = el.getBoundingClientRect()
  const area = layer.getBoundingClientRect()
  if (!area.width || !area.height) return
  // 以元素实际中心为准：九宫格锚点定位的是边缘，不能直接当作中心
  const layerX = (rect.left + rect.width / 2 - area.left) / area.width
  const layerY = (rect.top + rect.height / 2 - area.top) / area.height
  cameraDrag.value = {
    id: clip.id,
    followZoom: !!clip.followZoom,
    grabX: (event.clientX - (rect.left + rect.width / 2)) / area.width,
    grabY: (event.clientY - (rect.top + rect.height / 2)) / area.height,
    x: fromCameraLayer(clip, layerX, 'x'),
    y: fromCameraLayer(clip, layerY, 'y'),
    area: { left: area.left, top: area.top, width: area.width, height: area.height },
  }
  el.setPointerCapture?.(event.pointerId)
}

function onCameraPointerMove(event) {
  const d = cameraDrag.value
  if (!d) return
  const { area } = d
  const layerX = (event.clientX - area.left) / area.width - d.grabX
  const layerY = (event.clientY - area.top) / area.height - d.grabY
  cameraDrag.value = {
    ...d,
    x: fromCameraLayer({ followZoom: d.followZoom }, layerX, 'x'),
    y: fromCameraLayer({ followZoom: d.followZoom }, layerY, 'y'),
  }
}

/** 松开后保存自由坐标，不吸附九宫格；position 只用于高亮当前所在区域 */
function onCameraPointerUp() {
  const d = cameraDrag.value
  if (!d) return
  cameraDrag.value = null
  const x = Math.min(1, Math.max(0, d.x))
  const y = Math.min(1, Math.max(0, d.y))
  updateMediaClip(d.id, { x, y, position: nearestAnchor(x, y) })
}

/** 画框尺寸：有显式宽高用它，否则高度按 scale 推导并保持源视频比例 */
function cameraBox(clip) {
  const frame = screenFrame.value
  const scale = Number(clip.scale) || 1
  const canvasHeight = Number(clip.boxHeight) > 0
    ? Number(clip.boxHeight)
    : Math.min(0.72, 0.28 * scale) * frame.height
  let canvasWidth = Number(clip.boxWidth) > 0 ? Number(clip.boxWidth) : null
  // 柔和模糊需要在已知画框上做一圈玻璃边，缺省按正方形处理，与导出保持一致
  if (clip.frameStyle === 'soft' && canvasWidth == null) canvasWidth = canvasHeight
  return {
    width: canvasWidth == null ? null : sizeToCameraLayer(clip, canvasWidth, 'x'),
    height: sizeToCameraLayer(clip, canvasHeight, 'y'),
  }
}

/** 阴影强度 → 两层投影，比例对齐导出：外层远而淡，内层贴边定轮廓 */
function applyCameraShadow(style, clip) {
  const strength = cameraShadowStrength(clip.shadow)
  if (strength <= 0) return
  const ambient = `0 ${(13 * strength).toFixed(1)}px ${(28 * strength).toFixed(1)}px rgba(0, 0, 0, ${(0.5 * strength).toFixed(2)})`
  const contact = `0 ${(3 * strength).toFixed(1)}px ${(5 * strength).toFixed(1)}px rgba(0, 0, 0, ${(0.62 * strength).toFixed(2)})`
  style.boxShadow = `${ambient}, ${contact}`
}

/** 柔和模糊强度 → 羽化带宽与玻璃模糊量，交给 CSS 变量驱动遮罩渐变 */
function applySoftFrame(style, clip) {
  if (clip.frameStyle !== 'soft') return
  const level = cameraSoftBlur(clip.softBlur)
  style['--soft-band'] = `${Math.round(8 + 12 * level)}%`
  style['--glass-blur'] = `${(4 + 8 * level).toFixed(1)}px`
}

function cameraStyle(clip) {
  const box = cameraBox(clip)
  const mirror = clip.mirror ? ' scaleX(-1)' : ''
  const style = {
    height: `${box.height * 100}%`,
    width: box.width == null ? 'auto' : `${box.width * 100}%`,
    borderRadius: clip.shape === 'circle'
      ? '50%'
      : clip.shape === 'rect' ? '0' : `${Math.round((Number(clip.cornerRadius ?? 0.14)) * 100)}%`,
  }
  applyCameraShadow(style, clip)
  applySoftFrame(style, clip)
  const drag = cameraDrag.value
  if (drag && drag.id === clip.id) {
    const x = toCameraLayer(clip, drag.x, 'x')
    const y = toCameraLayer(clip, drag.y, 'y')
    style.left = `${x * 100}%`
    style.top = `${y * 100}%`
    style.right = 'auto'
    style.bottom = 'auto'
    style.transform = `translate(-50%, -50%)${mirror}`
    style.zIndex = 9
    return style
  }
  if (hasFreeCenter(clip)) {
    const x = toCameraLayer(clip, clip.x, 'x')
    const y = toCameraLayer(clip, clip.y, 'y')
    style.left = `${x * 100}%`
    style.top = `${y * 100}%`
    style.transform = `translate(-50%, -50%)${mirror}`
    return style
  }
  // 未自由定位时沿用九宫格锚点（相对录屏内框）
  const frame = screenFrame.value
  const margin = Number(clip.margin ?? 0.04)
  const position = clip.position || 'bottomRight'
  const layer = clip.followZoom
    ? { left: 0, top: 0, width: 1, height: 1 }
    : frame
  if (position.startsWith('top')) style.top = `${(layer.top + margin * layer.height) * 100}%`
  else if (position.startsWith('bottom')) style.bottom = `${(1 - layer.top - layer.height + margin * layer.height) * 100}%`
  else { style.top = '50%'; style.transform = `translateY(-50%)${mirror}` }
  if (position.endsWith('Left')) style.left = `${(layer.left + margin * layer.width) * 100}%`
  else if (position.endsWith('Right')) style.right = `${(1 - layer.left - layer.width + margin * layer.width) * 100}%`
  else {
    style.left = '50%'
    style.transform = style.transform ? `translate(-50%, -50%)${mirror}` : `translateX(-50%)${mirror}`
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
                <!-- 跟随缩放的摄像头：放在 zoom 层内，与录屏一起放大 -->
                <template v-for="clip in cameraZoomCameras" :key="clip.id">
                  <video :ref="(el) => setMediaElement(clip.id, el)"
                    class="camera-preview"
                    :class="[`shape-${clip.shape || 'round'}`, { selected: selectedMediaClipId === clip.id, dragging: cameraDrag && cameraDrag.id === clip.id, 'is-soft': clip.frameStyle === 'soft' }]"
                    :style="cameraStyle(clip)"
                    draggable="false"
                    @pointerdown="onCameraPointerDown($event, clip)"
                    @pointermove="onCameraPointerMove"
                    @pointerup="onCameraPointerUp"
                    @pointercancel="onCameraPointerUp"
                    @click.stop
                    :src="clip.videoUrl" muted playsinline preload="auto"></video>
                  <div v-if="clip.frameStyle === 'soft'" class="camera-glass"
                    :class="`shape-${clip.shape || 'round'}`" :style="cameraStyle(clip)"></div>
                </template>
              </div>
              <canvas v-if="previewSrc" ref="cursorCanvas" class="cursor-overlay-canvas" :width="canvasW" :height="canvasH"></canvas>
            </div>
          </div>
          <!-- 固定摄像头层：覆盖整幅场景，可拖到背景/留白区 -->
          <div class="scene-cameras">
            <template v-for="clip in cameraLayerCameras" :key="clip.id">
              <video :ref="(el) => setMediaElement(clip.id, el)"
                class="camera-preview"
                :class="[`shape-${clip.shape || 'round'}`, { selected: selectedMediaClipId === clip.id, dragging: cameraDrag && cameraDrag.id === clip.id, 'is-soft': clip.frameStyle === 'soft' }]"
                :style="cameraStyle(clip)"
                draggable="false"
                @pointerdown="onCameraPointerDown($event, clip)"
                @pointermove="onCameraPointerMove"
                @pointerup="onCameraPointerUp"
                @pointercancel="onCameraPointerUp"
                @click.stop
                :src="clip.videoUrl" muted playsinline preload="auto"></video>
              <div v-if="clip.frameStyle === 'soft'" class="camera-glass"
                :class="`shape-${clip.shape || 'round'}`" :style="cameraStyle(clip)"></div>
            </template>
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
/* 固定摄像头覆盖整幅场景，因此可以拖到背景与留白区 */
.scene-cameras { position: absolute; inset: 0; z-index: 5; pointer-events: none; }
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
.camera-preview { position: absolute; width: auto; max-width: 96%; object-fit: cover; overflow: hidden; pointer-events: auto; cursor: grab; touch-action: none; background: #111; z-index: 4; }
.camera-preview:hover { outline: 1px dashed rgba(255, 255, 255, 0.45); outline-offset: 2px; }
.camera-preview.selected { outline: 2px solid var(--color-primary, #4a7fd4); outline-offset: 2px; }
.camera-preview.dragging { cursor: grabbing; opacity: 0.92; }
.camera-preview.shape-circle { aspect-ratio: 1; }
/* 柔和模糊：整层向内羽化并渐隐，外圈叠加模糊，中心保持清晰，与原版一致 */
.camera-preview.is-soft {
  mask-image: linear-gradient(to right, transparent, #000 var(--soft-band, 10%), #000 calc(100% - var(--soft-band, 10%)), transparent),
    linear-gradient(to bottom, transparent, #000 var(--soft-band, 10%), #000 calc(100% - var(--soft-band, 10%)), transparent);
  mask-composite: intersect;
  -webkit-mask-image: linear-gradient(to right, transparent, #000 var(--soft-band, 10%), #000 calc(100% - var(--soft-band, 10%)), transparent),
    linear-gradient(to bottom, transparent, #000 var(--soft-band, 10%), #000 calc(100% - var(--soft-band, 10%)), transparent);
  -webkit-mask-composite: source-in;
}
.camera-preview.is-soft.shape-circle {
  mask-image: radial-gradient(closest-side, #000 82%, transparent 100%);
  -webkit-mask-image: radial-gradient(closest-side, #000 82%, transparent 100%);
}
/* 模糊从内向外逐渐加重，且向内侧淡出，观感是氛围光带而不是一圈硬边玻璃 */
.camera-glass {
  position: absolute; pointer-events: none; z-index: 5;
  backdrop-filter: blur(var(--glass-blur, 8px)) saturate(1.04);
  -webkit-backdrop-filter: blur(var(--glass-blur, 8px)) saturate(1.04);
  mask-image: linear-gradient(to bottom, #000, transparent var(--soft-band, 14%)),
    linear-gradient(to top, #000, transparent var(--soft-band, 14%)),
    linear-gradient(to right, #000, transparent var(--soft-band, 14%)),
    linear-gradient(to left, #000, transparent var(--soft-band, 14%));
  mask-size: 100% 100%;
  mask-repeat: no-repeat;
  -webkit-mask-image: linear-gradient(to bottom, #000, transparent var(--soft-band, 14%)),
    linear-gradient(to top, #000, transparent var(--soft-band, 14%)),
    linear-gradient(to right, #000, transparent var(--soft-band, 14%)),
    linear-gradient(to left, #000, transparent var(--soft-band, 14%));
  -webkit-mask-size: 100% 100%;
  -webkit-mask-repeat: no-repeat;
}
.camera-glass.shape-circle {
  mask-image: radial-gradient(closest-side, transparent 52%, #000 96%);
  -webkit-mask-image: radial-gradient(closest-side, transparent 52%, #000 96%);
}
.cursor-overlay-canvas { position: absolute; inset: 0; width: 100%; height: 100%; pointer-events: none; z-index: 5; }
</style>
