<script setup>
import AppIcon from '../AppIcon.vue'
import { clips } from '../../stores/editor.js'

const props = defineProps({ controller: { type: Object, required: true } })
const {
  showPublish, fmt, advanced, resolution, fps, advRes, customW, customH, encoder,
  pubError, visibleResolutions, publishSummary, exportState,
  exportProgress, exportedPath, toggleAdvanced, startExport, cancelExport, revealExport,
} = props.controller
</script>

<template>
  <transition name="pub">
    <div v-if="showPublish" class="publish-panel card">
      <div class="pub-body">
        <div class="pub-label">格式</div>
        <div class="pub-seg c2">
          <button class="seg-btn" :class="{ active: fmt === 'MP4' }" @click="fmt = 'MP4'">
            <AppIcon name="video" :size="13" /> MP4
          </button>
          <button class="seg-btn" :class="{ active: fmt === 'GIF' }" @click="fmt = 'GIF'">
            <AppIcon name="image" :size="13" /> GIF
          </button>
        </div>

        <div class="pub-label-row">
          <span class="pub-label">分辨率</span>
          <button class="adv-toggle" :class="{ on: advanced }" @click="toggleAdvanced" role="switch" :aria-checked="advanced">
            <span class="adv-track"><span class="adv-knob"></span></span>
            <span class="adv-text">高级</span>
          </button>
        </div>
        <div class="pub-grid">
          <button v-for="r in visibleResolutions" :key="r.id" class="pub-cell" :class="{ active: resolution === r.id }" @click="resolution = r.id">
            <b>{{ r.label }}</b>
            <span class="font-data">{{ r.size }}</span>
          </button>
        </div>

        <div class="pub-label">帧率</div>
        <div class="pub-seg">
          <button v-for="f in [24, 30, 60]" :key="f" class="seg-btn" :class="{ active: fps === f }" @click="fps = f">
            <span class="font-data">{{ f }}</span>
          </button>
        </div>

        <template v-if="advanced">
          <div class="pub-label">高级分辨率</div>
          <div class="pub-grid c2">
            <button class="pub-cell" :class="{ active: advRes === 'original' }" @click="advRes = 'original'">
              <b>原始</b>
              <span class="font-data">{{ clips[0]?.width || 1920 }} × {{ clips[0]?.height || 1080 }}</span>
            </button>
            <button class="pub-cell" :class="{ active: advRes === 'custom' }" @click="advRes = 'custom'">
              <b>自定义</b>
              <span v-if="advRes !== 'custom'" class="font-data">设置宽高</span>
              <span v-else class="custom-size">
                <input class="input font-data" type="number" v-model.number="customW" @click.stop /> ×
                <input class="input font-data" type="number" v-model.number="customH" @click.stop />
              </span>
            </button>
          </div>
        </template>

        <div class="pub-label">编码</div>
        <div class="pub-seg" :class="{ disabled: fmt === 'GIF' }">
          <button class="seg-btn" :class="{ active: encoder === 'fast' }" :disabled="fmt === 'GIF'" @click="encoder = 'fast'">快速</button>
          <button class="seg-btn" :class="{ active: encoder === 'balanced' }" :disabled="fmt === 'GIF'" @click="encoder = 'balanced'">均衡</button>
          <button class="seg-btn" :class="{ active: encoder === 'quality' }" :disabled="fmt === 'GIF'" @click="encoder = 'quality'">画质</button>
        </div>
        <div v-if="fmt === 'GIF'" class="pub-note">GIF 为动图格式，不含编码选项与音轨</div>
        <div v-if="pubError" class="pub-error">{{ pubError }}</div>
      </div>

      <div class="pub-foot">
        <button class="pub-export" :class="{ running: exportState === 'running' }" @click="startExport">
          <template v-if="exportState === 'running'">
            <span class="pub-progress-track"><span class="pub-progress" :style="{ width: exportProgress + '%' }"></span></span>
            <span class="pub-progress-text font-data">{{ Math.round(exportProgress) }}%</span>
          </template>
          <template v-else>
            <AppIcon name="upload" :size="15" />
            <span>导出视频</span>
          </template>
        </button>
        <button v-if="exportState === 'running'" class="pub-cancel" @click="cancelExport">取消导出</button>
        <div class="pub-summary font-data">{{ publishSummary }}</div>
        <div v-if="exportedPath && exportState === 'done'" class="pub-done">
          <span class="pd-icon"><AppIcon name="check" :size="13" /></span>
          <span class="pd-text">
            <span class="pd-label">已保存</span>
            <span class="pd-path font-data">{{ exportedPath }}</span>
          </span>
          <button class="pd-share" @click="revealExport">打开位置</button>
        </div>
        <div v-if="exportedPath && exportState === 'done'" class="pub-note">
          本产品不提供云分享，导出文件可直接用系统方式发送
        </div>
      </div>
    </div>
  </transition>
</template>

<style scoped>
.publish-panel { position: absolute; top: calc(100% + 10px); right: 0; z-index: 90; width: 252px; padding: 14px 14px 0; border-radius: var(--radius-lg); box-shadow: 0 18px 50px rgba(0,0,0,.28), var(--shadow-panel); display: flex; flex-direction: column; gap: 0; background: var(--surface-panel); max-height: calc(100vh - 90px); overflow: hidden; }
.pub-body { flex: 1 1 auto; min-height: 0; overflow-y: auto; overflow-x: hidden; padding-right: 4px; margin-right: -4px; padding-bottom: 4px; }
.pub-foot { flex: 0 0 auto; display: flex; flex-direction: column; padding-top: 12px; margin-top: 12px; border-top: 1px solid var(--border-color); background: var(--surface-panel); }
.pub-enter-active, .pub-leave-active { transition: opacity 160ms ease, transform 160ms cubic-bezier(.4,0,.2,1); }
.pub-enter-from, .pub-leave-to { opacity: 0; transform: translateY(-8px) scale(.98); }
.pub-label { font-size: 11px; font-weight: 700; color: var(--text-strong); margin: 12px 0 7px; }
.pub-label-row { display: flex; align-items: center; justify-content: space-between; margin: 12px 0 7px; }
.pub-label-row .pub-label { margin: 0; }
.pub-seg { display: grid; grid-template-columns: repeat(3, 1fr); gap: 7px; }
.pub-seg.c2 { grid-template-columns: repeat(2, 1fr); }
.seg-btn { display: flex; align-items: center; justify-content: center; gap: 5px; padding: 7px 4px; border-radius: var(--radius-sm); font-size: 11px; background: var(--surface-panel-2); border: 1.5px solid var(--border-color); color: var(--text-muted); transition: all var(--transition); }
.seg-btn:hover:not(:disabled) { border-color: var(--color-indicator); color: var(--text-base); }
.seg-btn.active { background: var(--surface-hover); border-color: var(--color-selected); color: var(--color-selected); font-weight: 600; }
.seg-btn:disabled { opacity: .45; cursor: not-allowed; }
.pub-seg.disabled { opacity: .55; }
.pub-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 7px; }
.pub-cell { display: flex; flex-direction: column; align-items: center; gap: 2px; padding: 8px 4px 7px; border-radius: var(--radius-sm); background: var(--surface-panel-2); border: 1.5px solid var(--border-color); transition: all var(--transition); min-width: 0; }
.pub-cell b { font-size: 11px; color: var(--text-strong); }
.pub-cell .font-data { font-size: 9px; color: var(--text-muted); }
.pub-cell:hover { border-color: var(--color-indicator); }
.pub-cell.active { background: var(--surface-hover); border-color: var(--color-selected); }
.pub-cell.active b, .pub-cell.active .font-data { color: var(--color-selected); }
.custom-size { display: flex; align-items: center; gap: 3px; font-size: 9px; color: var(--text-muted); }
.custom-size .input { width: 42px; padding: 2px 4px; font-size: 9px; text-align: center; }
.pub-note { margin-top: 7px; font-size: 9px; color: var(--text-muted); }
.pub-error { margin-top: 9px; padding: 8px 9px; border-radius: var(--radius-sm); font-size: 10px; color: var(--color-danger); background: color-mix(in srgb, var(--color-danger) 10%, transparent); border: 1px solid color-mix(in srgb, var(--color-danger) 26%, transparent); }
.pub-export { width: 100%; height: 40px; border-radius: var(--radius-md); display: flex; align-items: center; justify-content: center; gap: 8px; padding: 0 14px; background: var(--color-primary); color: var(--text-on-primary); font-size: 13px; font-weight: 600; transition: all var(--transition); overflow: hidden; position: relative; }
.pub-export svg { flex: 0 0 auto; display: block; margin-top: 1px; }
.pub-export:hover:not(.running) { background: var(--color-selected); }
.pub-export.running { cursor: progress; }
.pub-progress-track { display: block; flex: 1; height: 6px; margin: 0 12px; border-radius: 999px; background: rgba(255,255,255,.28); overflow: hidden; }
/* span 默认是行内元素，不设 display:block 时 width 百分比完全不生效，进度条看起来不会走 */
.pub-progress { display: block; height: 100%; border-radius: 999px; background: #fff; transition: width 120ms linear; }
.pub-progress-text { font-size: 11px; margin-right: 12px; color: #fff; flex: 0 0 auto; }
.pub-cancel { margin-top: 8px; width: 100%; height: 30px; border-radius: var(--radius-sm); font-size: 11px; color: var(--color-danger); background: color-mix(in srgb, var(--color-danger) 8%, transparent); border: 1px solid color-mix(in srgb, var(--color-danger) 28%, transparent); transition: all var(--transition); }
.pub-cancel:hover { background: var(--color-danger); color: #fff; border-color: var(--color-danger); }
.pub-summary { margin-top: 9px; text-align: center; font-size: 9px; color: var(--text-muted); }
.pub-done { display: flex; align-items: center; gap: 7px; margin-top: 9px; padding: 8px 9px; border-radius: var(--radius-sm); background: color-mix(in srgb, var(--color-success) 10%, transparent); border: 1px solid color-mix(in srgb, var(--color-success) 26%, transparent); }
.pd-icon { color: var(--color-success); display: grid; place-items: center; flex: 0 0 auto; }
.pd-text { flex: 1; min-width: 0; display: flex; flex-direction: column; line-height: 1.4; }
.pd-label { font-size: 9px; color: var(--color-success); }
.pd-path { font-size: 9px; color: var(--text-muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.pd-share { flex: 0 0 auto; padding: 4px 10px; border-radius: 5px; font-size: 10px; font-weight: 600; color: var(--color-selected); background: var(--surface-panel); border: 1px solid var(--color-indicator); transition: all var(--transition); }
.pd-share:hover { background: var(--color-selected); color: #fff; border-color: var(--color-selected); }
</style>
