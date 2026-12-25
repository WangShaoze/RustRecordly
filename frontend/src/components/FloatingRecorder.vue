<script setup>
import { ref, computed, onMounted, onBeforeUnmount } from 'vue'
import AppIcon from './AppIcon.vue'

/**
 * 录制悬浮控制条（独立置顶窗口）
 * ------------------------------------------------------------
 * 视觉走专业录屏工具（CleanShot / Loom）的深色玻璃 HUD 路线：
 * 这块条会浮在任意桌面上，必须脱离应用主题自洽——深色半透明 + 背景模糊 +
 * 柔和投影，任何壁纸下都清晰可读，而不是像「贴片」一样糊在屏幕上。
 *
 * 层级：状态（脉冲红点 + 计时）→ 次级操作 → 主操作（停止）/ 危险操作（丢弃）
 */
const props = defineProps({
  state: { type: String, default: 'idle' }, // idle | countdown | recording | paused | stopping
  elapsed: { type: Number, default: 0 },
  micOn: { type: Boolean, default: true },
  systemAudioOn: { type: Boolean, default: false },
  cameraOn: { type: Boolean, default: false },
  sourceLabel: { type: String, default: 'Screen 1' },
  countdownSeconds: { type: Number, default: 3 },
  countdownValue: { type: Number, default: 0 },
  windowMode: { type: Boolean, default: false },
})

const emit = defineEmits([
  'toggle-record',
  'toggle-pause',
  'discard',
  'cancel-countdown',
  'open-main',
  'close',
])

// 浏览器原型里的浮层拖拽；独立 Tauri 窗口由 data-tauri-drag-region 接管。
const pos = ref({ x: 0, y: 0 })
const dragging = ref(false)
let startPointer = { x: 0, y: 0 }
let startPos = { x: 0, y: 0 }
let initialized = false

function onPointerDown(e) {
  if (props.windowMode) return
  if (e.target.closest('button')) return
  dragging.value = true
  startPointer = { x: e.clientX, y: e.clientY }
  startPos = { ...pos.value }
  window.addEventListener('pointermove', onPointerMove)
  window.addEventListener('pointerup', onPointerUp)
}

function onPointerMove(e) {
  if (!dragging.value) return
  pos.value = {
    x: Math.max(0, Math.min(window.innerWidth - 320, startPos.x + e.clientX - startPointer.x)),
    y: Math.max(0, Math.min(window.innerHeight - 60, startPos.y + e.clientY - startPointer.y)),
  }
}

function onPointerUp() {
  dragging.value = false
  window.removeEventListener('pointermove', onPointerMove)
  window.removeEventListener('pointerup', onPointerUp)
}

onMounted(() => {
  pos.value = { x: Math.max(0, (window.innerWidth - 260) / 2), y: window.innerHeight - 120 }
  initialized = true
})

onBeforeUnmount(() => {
  window.removeEventListener('pointermove', onPointerMove)
  window.removeEventListener('pointerup', onPointerUp)
})

const timeDisplay = computed(() => {
  const total = Math.floor(props.elapsed / 1000)
  const h = String(Math.floor(total / 3600)).padStart(2, '0')
  // 这里必须 Math.floor：漏掉会算出 0.0166… 这种小数，显示成 "00:0.0166…:01"
  const m = String(Math.floor((total % 3600) / 60)).padStart(2, '0')
  const s = String(total % 60).padStart(2, '0')
  return `${h}:${m}:${s}`
})

const isRecording = computed(() => props.state === 'recording')
const isPaused = computed(() => props.state === 'paused')
const isCountdown = computed(() => props.state === 'countdown')
const isStopping = computed(() => props.state === 'stopping')
const isActive = computed(() => isRecording.value || isPaused.value)

// 倒计时剩余秒数：优先用主窗口推来的实时值，缺失时退回设置值
const countdownNum = computed(() =>
  props.countdownValue > 0 ? props.countdownValue : props.countdownSeconds,
)
</script>

<template>
  <div
    class="hud"
    :class="{
      recording: isRecording,
      paused: isPaused,
      countdown: isCountdown,
      dragging,
      'window-mode': windowMode,
    }"
    :data-tauri-drag-region="windowMode ? '' : null"
    :style="!windowMode && initialized ? { left: pos.x + 'px', top: pos.y + 'px' } : {}"
    @pointerdown="onPointerDown"
  >
    <!-- ============ 倒计时 ============ -->
    <template v-if="isCountdown">
      <span class="cd-ring">
        <span class="cd-num font-data">{{ countdownNum }}</span>
      </span>
      <span class="cd-hint">准备录制 · 点击取消</span>
      <span class="hud-sep"></span>
      <button class="hud-btn" title="打开主窗口" @click="emit('open-main')">
        <AppIcon name="window" :size="16" />
      </button>
    </template>

    <!-- ============ 录制中 / 已暂停 ============ -->
    <template v-else-if="isActive">
      <!-- 状态：脉冲红点 + 计时 -->
      <span class="status">
        <span class="status-dot"></span>
        <span class="hud-time font-data">{{ timeDisplay }}</span>
      </span>
      <span v-if="isPaused" class="paused-chip font-data">PAUSED</span>

      <span class="hud-sep"></span>

      <!-- 次级操作 -->
      <button
        class="hud-btn"
        :class="{ warn: isPaused }"
        :title="isPaused ? '继续录制' : '暂停录制'"
        @click="emit('toggle-pause')"
      >
        <AppIcon :name="isPaused ? 'play' : 'pause'" :size="16" />
      </button>
      <button class="hud-btn" title="打开主窗口" @click="emit('open-main')">
        <AppIcon name="window" :size="16" />
      </button>

      <span class="hud-sep"></span>

      <!-- 危险操作 + 主操作 -->
      <button class="hud-btn danger" title="丢弃本次录制" @click="emit('discard')">
        <AppIcon name="trash" :size="16" />
      </button>
      <button class="hud-stop" title="停止录制并保存" @click="emit('toggle-record')">
        <span class="stop-shape"></span>
      </button>
    </template>

    <!-- ============ 封装中 ============ -->
    <template v-else-if="isStopping">
      <span class="spinner"></span>
      <span class="hud-note">正在封装视频…</span>
    </template>

    <!-- ============ 待机 ============ -->
    <template v-else>
      <button class="hud-rec" title="开始录制" @click="emit('toggle-record')">
        <span class="rec-shape"></span>
      </button>
      <span class="hud-note">{{ sourceLabel }}</span>
      <span class="hud-sep"></span>
      <button class="hud-btn" title="打开主窗口" @click="emit('open-main')">
        <AppIcon name="window" :size="16" />
      </button>
    </template>
  </div>
</template>

<style scoped>
/* ------------------------------------------------------------------
   深色玻璃 HUD：悬浮在任意桌面上都要成立，因此不跟随应用主题
   ------------------------------------------------------------------ */
.hud {
  position: fixed;
  z-index: 200;
  display: flex;
  align-items: center;
  gap: 6px;
  height: 56px;
  padding: 0 12px 0 16px;
  border-radius: 18px;
  background: linear-gradient(180deg, rgba(34, 37, 45, 0.95), rgba(18, 20, 26, 0.97));
  border: 1px solid rgba(255, 255, 255, 0.12);
  /* 独立窗口模式采用不透明窗口 + Win32 SetWindowRgn 圆角裁切：
     Tauri 的 transparent(true) 会启用 softbuffer/DirectComposition，
     即使顶层窗口设置了 WDA_EXCLUDEFROMCAPTURE，WebView2 子窗口树在
     DXGI Desktop Duplication 里仍会留下一个 500×100 的纯黑矩形。
     不透明窗口可以让系统真正把悬浮条从录屏中剔除，圆角由窗口区域保证。 */
  box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.10);
  color: #f2f4f8;
  user-select: none;
  -webkit-user-select: none;
  transition: box-shadow 200ms ease, background 200ms ease, border-color 200ms ease;
}
.hud.window-mode {
  position: static;
  width: 100%;
  height: 100%;
  margin: 0;
  box-sizing: border-box;
  border-radius: 0;
  border: none;
  background: linear-gradient(180deg, #22252d, #12141a);
}
.hud.dragging {
  cursor: grabbing;
  box-shadow: 0 2px 6px rgba(0, 0, 0, 0.5), inset 0 1px 0 rgba(255, 255, 255, 0.10);
}

/* 录制中：轻微红色描边暗示状态（底色保持中性，避免发褐） */
.hud.recording {
  border-color: rgba(255, 59, 71, 0.42);
  background: linear-gradient(180deg, rgba(38, 30, 34, 0.92), rgba(22, 18, 21, 0.94));
}
.hud.window-mode.recording {
  background: linear-gradient(180deg, #261e22, #161214);
}
/* 暂停：琥珀色描边 */
.hud.paused {
  border-color: rgba(255, 176, 32, 0.46);
  background: linear-gradient(180deg, rgba(40, 34, 26, 0.92), rgba(24, 21, 17, 0.94));
}
.hud.window-mode.paused {
  background: linear-gradient(180deg, #28221a, #181512);
}

/* ---------- 状态点：呼吸光环 ---------- */
.status {
  display: flex;
  align-items: center;
  gap: 9px;
}
.status-dot {
  position: relative;
  width: 9px;
  height: 9px;
  border-radius: 50%;
  background: #ff3b47;
  flex: 0 0 auto;
}
.status-dot::after {
  content: '';
  position: absolute;
  inset: -4px;
  border-radius: 50%;
  border: 1.5px solid rgba(255, 59, 71, 0.55);
  animation: halo 1.8s ease-out infinite;
}
.hud.paused .status-dot { background: #ffb020; }
.hud.paused .status-dot::after {
  border-color: rgba(255, 176, 32, 0.55);
  animation: none;
}
@keyframes halo {
  0% { transform: scale(0.72); opacity: 0.95; }
  70% { transform: scale(1.45); opacity: 0; }
  100% { transform: scale(1.45); opacity: 0; }
}

.hud-time {
  font-size: 15px;
  font-weight: 600;
  letter-spacing: 0.4px;
  font-variant-numeric: tabular-nums;
  color: #ffffff;
  min-width: 62px;
}
.hud.paused .hud-time { color: #ffc65c; }

/* 暂停徽标 */
.paused-chip {
  font-size: 9px;
  font-weight: 700;
  letter-spacing: 0.8px;
  color: #ffc65c;
  background: rgba(255, 176, 32, 0.16);
  border: 1px solid rgba(255, 176, 32, 0.34);
  padding: 2px 6px;
  border-radius: 5px;
}

/* ---------- 分隔线 ---------- */
.hud-sep {
  width: 1px;
  height: 22px;
  background: rgba(255, 255, 255, 0.16);
  margin: 0 4px;
  flex: 0 0 auto;
}

/* ---------- 次级按钮 ---------- */
.hud-btn {
  width: 32px;
  height: 32px;
  min-width: 32px;
  padding: 0;
  border-radius: 9px;
  display: grid;
  place-items: center;
  color: rgba(242, 244, 248, 0.72);
  background: transparent;
  transition: background 140ms ease, color 140ms ease, transform 140ms ease;
}
.hud-btn:hover {
  background: rgba(255, 255, 255, 0.12);
  color: #ffffff;
}
.hud-btn:active { transform: scale(0.94); }
.hud-btn.warn { color: #ffc65c; }
.hud-btn.warn:hover { background: rgba(255, 176, 32, 0.16); }
.hud-btn.danger:hover {
  background: rgba(255, 59, 71, 0.16);
  color: #ff6b73;
}

/* ---------- 主操作：停止（实心红） ---------- */
.hud-stop {
  width: 38px;
  height: 32px;
  min-width: 38px;
  padding: 0;
  border-radius: 9px;
  display: grid;
  place-items: center;
  background: #ff3b47;
  box-shadow: 0 3px 10px rgba(255, 59, 71, 0.34);
  transition: background 140ms ease, transform 140ms ease, box-shadow 140ms ease;
}
.hud-stop:hover {
  background: #ff5560;
  box-shadow: 0 4px 14px rgba(255, 59, 71, 0.46);
}
.hud-stop:active { transform: scale(0.95); }
.stop-shape {
  width: 13px;
  height: 13px;
  border-radius: 3px;
  background: #ffffff;
}

/* ---------- 待机：录制按钮 ---------- */
.hud-rec {
  width: 34px;
  height: 34px;
  min-width: 34px;
  padding: 0;
  border-radius: 50%;
  display: grid;
  place-items: center;
  background: radial-gradient(circle at 50% 38%, rgba(255, 59, 71, 0.30), rgba(255, 59, 71, 0.12) 72%);
  border: 1px solid rgba(255, 59, 71, 0.26);
  box-shadow: 0 0 0 4px rgba(255, 59, 71, 0.05);
  transition: background 160ms ease, transform 160ms ease;
}
.hud-rec:hover { background: radial-gradient(circle at 50% 38%, rgba(255, 59, 71, 0.42), rgba(255, 59, 71, 0.18) 72%); }
.hud-rec:active { transform: scale(0.94); }
.rec-shape {
  width: 14px;
  height: 14px;
  border-radius: 50%;
  background: #ff3b47;
  box-shadow: 0 0 0 3px rgba(255, 59, 71, 0.18), 0 2px 8px rgba(255, 59, 71, 0.40);
}

/* ---------- 倒计时 ---------- */
.cd-ring {
  width: 34px;
  height: 34px;
  border-radius: 50%;
  display: grid;
  place-items: center;
  border: 2px solid rgba(255, 59, 71, 0.55);
  background: rgba(255, 59, 71, 0.12);
  animation: cdPulse 1s ease-in-out infinite;
}
.cd-num {
  font-size: 15px;
  font-weight: 700;
  color: #ff6b73;
}
@keyframes cdPulse {
  0%, 100% { transform: scale(1); opacity: 1; }
  50% { transform: scale(1.09); opacity: 0.82; }
}
.cd-hint {
  font-size: 11.5px;
  color: rgba(242, 244, 248, 0.68);
  white-space: nowrap;
}

/* ---------- 文本 ---------- */
.hud-note {
  font-size: 12px;
  color: rgba(242, 244, 248, 0.72);
  max-width: 150px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* ---------- 封装中转圈 ---------- */
.spinner {
  width: 15px;
  height: 15px;
  border-radius: 50%;
  border: 2px solid rgba(255, 255, 255, 0.18);
  border-top-color: #ffffff;
  animation: spin 700ms linear infinite;
  flex: 0 0 auto;
}
@keyframes spin { to { transform: rotate(360deg); } }

@media (prefers-reduced-motion: reduce) {
  .status-dot::after, .cd-ring, .spinner { animation: none; }
}
</style>
