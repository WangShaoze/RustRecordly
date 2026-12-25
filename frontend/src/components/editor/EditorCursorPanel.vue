<script setup>
import { ref } from 'vue'
import AppIcon from '../AppIcon.vue'
import { cursorCfg, cursorPresets, clickEffects, effectColors } from '../../stores/cursor.js'

defineProps({ totalClicksCount: { type: Number, required: true } })
const emit = defineEmits(['jump-to-next-click'])
const cursorAdvanced = ref(true)
const customEffectColors = ref([])
const effectColorInput = ref(null)
function addCustomEffectColor(e) {
  const color = e.target.value
  if (color) {
    customEffectColors.value.unshift(color)
    cursorCfg.effectColor = color
  }
  e.target.value = ''
}
</script>

<template>
  <div class="left-content cursor-panel">
    <div class="scene-sticky-top">
      <div class="scene-head-row">
        <span class="scene-title">光标</span>
        <button class="adv-toggle" :class="{ on: cursorAdvanced }" @click="cursorAdvanced = !cursorAdvanced" role="switch" :aria-checked="cursorAdvanced">
          <span class="adv-track"><span class="adv-knob"></span></span>
          <span class="adv-text">高级</span>
        </button>
      </div>
    </div>
    <div class="cursor-scroll-body">
      <div class="cursor-live-bar">
        <span class="cursor-stat font-data">点击 {{ totalClicksCount }} 次</span>
        <button class="mini-action-btn" :disabled="!totalClicksCount" @click="emit('jump-to-next-click')">跳到下一处点击</button>
      </div>
      <template v-if="cursorAdvanced">
        <div class="scene-row"><span>显示光标</span><button class="adv-toggle mini" :class="{ on: cursorCfg.showCursor }" @click="cursorCfg.showCursor = !cursorCfg.showCursor" role="switch" :aria-checked="cursorCfg.showCursor"><span class="adv-track"><span class="adv-knob"></span></span></button></div>
        <div class="scene-row"><span>点击时播放特效</span><button class="adv-toggle mini" :class="{ on: cursorCfg.clickPlay }" @click="cursorCfg.clickPlay = !cursorCfg.clickPlay" role="switch" :aria-checked="cursorCfg.clickPlay"><span class="adv-track"><span class="adv-knob"></span></span></button></div>
      </template>
      <div class="scene-row"><span>始终使用默认光标</span><button class="adv-toggle mini" :class="{ on: cursorCfg.defaultOnly }" @click="cursorCfg.defaultOnly = !cursorCfg.defaultOnly" role="switch" :aria-checked="cursorCfg.defaultOnly"><span class="adv-track"><span class="adv-knob"></span></span></button></div>
      <div class="cursor-grid">
        <button v-for="(p, i) in cursorPresets" :key="p.icon" class="cursor-tile" :class="{ active: !cursorCfg.defaultOnly && cursorCfg.preset === i }" :title="p.name" @click="cursorCfg.preset = i; cursorCfg.defaultOnly = false">
          <AppIcon :name="p.icon" :size="18" />
        </button>
      </div>
      <div class="cursor-size-row">
        <AppIcon name="cursorLight" :size="12" />
        <input type="range" v-model.number="cursorCfg.size" min="5" max="100" />
        <AppIcon name="cursorBold" :size="16" />
      </div>
      <div class="cursor-section-title">点击效果</div>
      <div class="cursor-effect-grid seven">
        <button v-for="(e, i) in clickEffects" :key="e.icon" class="cursor-effect-tile" :class="{ active: cursorCfg.clickEffect === i }" :title="e.name" @click="cursorCfg.clickEffect = i">
          <AppIcon :name="e.icon" :size="18" />
        </button>
      </div>
      <template v-if="cursorAdvanced">
        <div class="cursor-section-title">效果颜色</div>
        <div class="effect-color-grid">
          <button v-for="c in effectColors" :key="c" class="effect-swatch" :class="{ active: cursorCfg.effectColor.toLowerCase() === c.toLowerCase() }" :style="{ background: c }" @click="cursorCfg.effectColor = c">
            <AppIcon v-if="cursorCfg.effectColor.toLowerCase() === c.toLowerCase()" name="check" :size="11" />
          </button>
          <button v-for="c in customEffectColors" :key="c" class="effect-swatch" :class="{ active: cursorCfg.effectColor.toLowerCase() === c.toLowerCase() }" :style="{ background: c }" @click="cursorCfg.effectColor = c">
            <AppIcon v-if="cursorCfg.effectColor.toLowerCase() === c.toLowerCase()" name="check" :size="11" />
          </button>
          <button class="custom-effect" @click="effectColorInput.click()"><span class="custom-dot" :style="{ background: cursorCfg.effectColor }"></span>自定义颜色</button>
          <input ref="effectColorInput" type="color" class="hidden-file" @input="addCustomEffectColor" />
        </div>
        <div class="scene-slider-row"><label>效果大小 <span class="font-data">{{ cursorCfg.effectSize }}</span></label><input type="range" v-model.number="cursorCfg.effectSize" min="5" max="100" /></div>
        <div class="scene-slider-row"><label>效果不透明度 <span class="font-data">{{ cursorCfg.effectOpacity }}</span></label><input type="range" v-model.number="cursorCfg.effectOpacity" min="0" max="100" /></div>
        <div class="scene-slider-row"><label>效果持续时间 <span class="font-data">{{ cursorCfg.effectDuration }}</span></label><input type="range" v-model.number="cursorCfg.effectDuration" min="0" max="100" /></div>
        <div class="scene-row"><span>点击回弹（光标缩放）</span><button class="adv-toggle mini" :class="{ on: cursorCfg.clickZoom }" @click="cursorCfg.clickZoom = !cursorCfg.clickZoom" role="switch" :aria-checked="cursorCfg.clickZoom"><span class="adv-track"><span class="adv-knob"></span></span></button></div>
        <div class="scene-slider-row" v-if="cursorCfg.clickZoom"><label>点击缩放强度 <span class="font-data">{{ cursorCfg.clickZoomStrength }}</span></label><input type="range" v-model.number="cursorCfg.clickZoomStrength" min="0" max="100" /></div>
        <div class="scene-slider-row" v-if="cursorCfg.clickZoom"><label>弹跳速度 <span class="font-data">{{ cursorCfg.bounceSpeed }}</span></label><input type="range" v-model.number="cursorCfg.bounceSpeed" min="0" max="100" /></div>
        <div class="scene-slider-row"><label>轨迹平滑 <span class="font-data">{{ cursorCfg.sway }}</span></label><input type="range" v-model.number="cursorCfg.sway" min="0" max="100" /></div>
        <div class="scene-row"><span>闲置时隐藏光标</span><button class="adv-toggle mini" :class="{ on: cursorCfg.idleHide }" @click="cursorCfg.idleHide = !cursorCfg.idleHide" role="switch" :aria-checked="cursorCfg.idleHide"><span class="adv-track"><span class="adv-knob"></span></span></button></div>
      </template>
      <template v-else>
        <div class="scene-row"><span>闲置时隐藏</span><button class="adv-toggle mini" :class="{ on: cursorCfg.idleHide }" @click="cursorCfg.idleHide = !cursorCfg.idleHide" role="switch" :aria-checked="cursorCfg.idleHide"><span class="adv-track"><span class="adv-knob"></span></span></button></div>
      </template>
      <div class="cursor-section-title">自动缩放</div>
      <div class="scene-row"><span>自动生成点击缩放</span><button class="adv-toggle mini" :class="{ on: cursorCfg.autoZoomEnabled }" @click="cursorCfg.autoZoomEnabled = !cursorCfg.autoZoomEnabled" role="switch" :aria-checked="cursorCfg.autoZoomEnabled"><span class="adv-track"><span class="adv-knob"></span></span></button></div>
      <div class="scene-slider-row"><label>默认放大倍率 <span class="font-data">{{ cursorCfg.autoZoomAmount.toFixed(1) }}x</span></label><input type="range" v-model.number="cursorCfg.autoZoomAmount" min="1.2" max="3" step="0.1" /></div>
      <div class="cursor-auto-note font-data">新录制会按鼠标点击位置自动放大。所有光标与点击特效设置都会同步应用到导出视频。</div>
    </div>
  </div>
</template>

<style scoped>
.cursor-panel { padding: 0; gap: 0; overflow: hidden; }
.cursor-scroll-body { flex: 1 1 auto; min-height: 0; overflow-y: auto; padding: 8px 12px 14px; }
.cursor-grid { display: grid; grid-template-columns: repeat(4, 1fr); gap: 6px; padding: 6px 2px 8px; flex: 0 0 auto; }
.cursor-tile, .cursor-effect-tile { aspect-ratio: 1; border-radius: 6px; background: var(--surface-inset); border: 1.5px solid transparent; display: grid; place-items: center; color: var(--text-base); transition: all var(--transition); }
.cursor-tile.active, .cursor-effect-tile.active { background: var(--surface-active); border-color: var(--color-indicator); color: var(--color-primary); }
.cursor-size-row { display: flex; align-items: center; gap: 6px; padding: 2px 2px 8px; color: var(--text-muted); flex: 0 0 auto; }
.cursor-size-row input { flex: 1; min-width: 0; height: 4px; accent-color: var(--color-selected); }
.cursor-section-title { font-size: 11px; font-weight: 600; color: var(--text-strong); padding: 6px 2px 4px; flex: 0 0 auto; }
.cursor-effect-grid { display: grid; grid-template-columns: repeat(4, 1fr); gap: 6px; padding: 2px 2px 8px; flex: 0 0 auto; }
.cursor-effect-grid.seven { grid-template-columns: repeat(7, 1fr); gap: 4px; }
.cursor-effect-grid.seven .cursor-effect-tile { padding: 6px 0; }
.cursor-live-bar { display: flex; align-items: center; justify-content: space-between; gap: 6px; padding: 6px 0 10px; border-bottom: 1px dashed var(--border-color); margin-bottom: 6px; }
.cursor-stat { font-size: 11px; color: var(--color-primary); font-weight: 600; }
.mini-action-btn { padding: 4px 8px; border-radius: 5px; border: 1px solid var(--border-color); background: var(--surface-panel-2); color: var(--text-base); font-size: 10px; cursor: pointer; }
.mini-action-btn:hover:not(:disabled) { border-color: var(--color-primary); color: var(--color-primary); }
.mini-action-btn:disabled { opacity: .45; cursor: not-allowed; }
.cursor-auto-note { font-size: 10px; line-height: 1.5; color: var(--text-muted); padding: 4px 2px 10px; }
.cursor-effect-tile { color: var(--text-muted); }
.effect-color-grid { display: flex; flex-wrap: wrap; gap: 6px; padding: 2px 2px 8px; flex: 0 0 auto; }
.effect-swatch { width: 24px; height: 24px; border-radius: 6px; border: 1.5px solid var(--border-color); display: grid; place-items: center; color: #fff; }
.effect-swatch.active { border-color: var(--color-selected); box-shadow: 0 0 0 2px color-mix(in srgb, var(--color-selected) 30%, transparent); }
.custom-effect { display: flex; align-items: center; gap: 6px; padding: 5px 8px; border-radius: 6px; background: var(--surface-inset); color: var(--text-base); font-size: 10px; }
.custom-dot { width: 12px; height: 12px; border-radius: 3px; background: var(--border-strong); }
</style>
