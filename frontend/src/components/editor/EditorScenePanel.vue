<script setup>
import AppIcon from '../AppIcon.vue'

const props = defineProps({ controller: { type: Object, required: true } })
const {
  sceneTabs, sideMarginItems, cropSides, sceneTab, sceneAdvanced, sceneFileInput,
  sceneVideoInput, colorPickerOpen, pickerHue, pickerSat, pickerVal, pickerHex, svEl,
  selectedScene, sceneChoiceItems, sceneLinkSides, scenePadding, sideMargins,
  sceneBlur, sceneShadow, sceneRadius, removeTitleBg, cropOpen, crop,
  openScenePicker, onSceneUpload, applyHex, onSvDown, addPickerColor,
} = props.controller
</script>

<template>
  <div class="left-content scene-panel">
    <div class="scene-sticky-top">
      <div class="scene-head-row">
        <span class="scene-title">场景</span>
        <button class="adv-toggle" :class="{ on: sceneAdvanced }" @click="sceneAdvanced = !sceneAdvanced" role="switch" :aria-checked="sceneAdvanced">
          <span class="adv-track"><span class="adv-knob"></span></span>
          <span class="adv-text">高级</span>
        </button>
      </div>
    </div>
    <div class="scene-scroll-body">
      <div class="scene-seg">
        <button v-for="t in sceneTabs" :key="t.id" :class="{ active: sceneTab === t.id }" @click="sceneTab = t.id; colorPickerOpen = false">{{ t.label }}</button>
      </div>
      <div class="scene-media">
        <div class="scene-grid">
          <button class="scene-upload" :title="sceneTab === 'image' ? '上传本地图片' : sceneTab === 'video' ? '上传本地视频' : '添加颜色'" @click="openScenePicker(sceneTab)">
            <AppIcon name="plus" :size="16" />
          </button>
          <button v-for="it in sceneChoiceItems" :key="it.id" class="scene-swatch" :class="{ active: selectedScene === it.id }"
            :style="{ background: it.css }" :title="it.name" @click="selectedScene = it.id; colorPickerOpen = false">
            <AppIcon v-if="sceneTab === 'video'" name="play" :size="14" />
          </button>
        </div>
        <transition name="dlg">
          <div v-if="colorPickerOpen" class="color-picker" @click.stop>
            <button class="cp-close" title="关闭" @click="colorPickerOpen = false">×</button>
            <div ref="svEl" class="cp-sv"
              :style="{ background: `linear-gradient(to top, #000, transparent), linear-gradient(to right, #fff, hsl(${pickerHue}, 100%, 50%))` }"
              @pointerdown="onSvDown">
              <span class="cp-cursor" :style="{ left: pickerSat + '%', top: (100 - pickerVal) + '%' }"></span>
            </div>
            <input class="cp-hue" type="range" v-model.number="pickerHue" min="0" max="360" />
            <div class="cp-actions">
              <input class="cp-hex" v-model="pickerHex" @change="applyHex" />
              <button class="cp-add" @click="addPickerColor(false)">添加</button>
            </div>
            <button class="cp-gradient" @click="addPickerColor(true)">创建自定义渐变</button>
          </div>
        </transition>
      </div>
      <input ref="sceneFileInput" type="file" accept="image/*" class="hidden-file" @change="onSceneUpload($event, 'image')" />
      <input ref="sceneVideoInput" type="file" accept="video/*" class="hidden-file" @change="onSceneUpload($event, 'video')" />
      <div class="scene-divider"></div>
      <div class="scene-row">
        <span>关联各侧边距</span>
        <button class="adv-toggle mini" :class="{ on: sceneLinkSides }" @click="sceneLinkSides = !sceneLinkSides" role="switch" :aria-checked="sceneLinkSides">
          <span class="adv-track"><span class="adv-knob"></span></span>
        </button>
      </div>
      <div v-if="sceneLinkSides" class="scene-slider-row">
        <label>内边距 <span class="font-data">{{ scenePadding }}</span></label>
        <input type="range" v-model.number="scenePadding" min="0" max="30" />
      </div>
      <div v-else class="side-margin-grid">
        <div v-for="s in sideMarginItems" :key="s.key" class="side-margin-item">
          <label>{{ s.label }} <span class="font-data">{{ sideMargins[s.key] }}</span></label>
          <input type="range" v-model.number="sideMargins[s.key]" min="0" max="30" />
        </div>
      </div>
      <div class="scene-slider-row">
        <label>模糊 <span class="font-data">{{ sceneBlur }}</span></label>
        <input type="range" v-model.number="sceneBlur" min="0" max="24" />
      </div>
      <div class="scene-slider-row">
        <label>阴影 <span class="font-data">{{ sceneShadow }}</span></label>
        <input type="range" v-model.number="sceneShadow" min="0" max="100" />
      </div>
      <template v-if="sceneAdvanced">
        <div class="scene-slider-row">
          <label>圆角半径 <span class="font-data">{{ sceneRadius }}</span></label>
          <div class="radius-control">
            <AppIcon name="squareCorner" :size="14" class="radius-icon" />
            <input type="range" v-model.number="sceneRadius" min="0" max="40" />
            <AppIcon name="roundCorner" :size="14" class="radius-icon" />
          </div>
        </div>
        <div class="scene-row">
          <span>移除背景</span>
          <button class="adv-toggle mini" :class="{ on: removeTitleBg }" @click="removeTitleBg = !removeTitleBg" role="switch" :aria-checked="removeTitleBg">
            <span class="adv-track"><span class="adv-knob"></span></span>
          </button>
        </div>
        <div class="crop-details">
          <button class="crop-head" @click="cropOpen = !cropOpen">
            <span>裁剪详情</span>
            <AppIcon name="chevronDown" :size="14" :class="{ open: cropOpen }" />
          </button>
          <div v-if="cropOpen" class="crop-body">
            <div class="crop-subhead">裁剪</div>
            <div v-for="s in cropSides" :key="s.key" class="scene-slider-row">
              <label>{{ s.label }} <span class="font-data">{{ crop[s.key] }}</span></label>
              <input type="range" v-model.number="crop[s.key]" min="0" max="40" />
            </div>
          </div>
        </div>
      </template>
    </div>
  </div>
</template>

<style scoped>
.scene-panel { padding: 0; gap: 0; overflow: hidden; }
.scene-scroll-body { flex: 1 1 auto; min-height: 0; overflow-y: auto; padding: 8px 12px 14px; }
.scene-seg { display: grid; grid-template-columns: repeat(3, 1fr); gap: 6px; margin-bottom: 10px; flex: 0 0 auto; }
.scene-seg button { padding: 6px 0; border-radius: var(--radius-sm); background: var(--surface-panel-2); border: 1.5px solid var(--border-color); color: var(--text-muted); font-size: 11px; transition: all var(--transition); }
.scene-seg button:hover { border-color: var(--color-indicator); color: var(--text-base); }
.scene-seg button.active { background: var(--surface-hover); border-color: var(--color-selected); color: var(--color-selected); font-weight: 600; }
.scene-media { position: relative; flex: 0 0 auto; }
.scene-grid { display: grid; grid-template-columns: repeat(4, 1fr); gap: 6px; flex: 0 0 auto; }
.scene-swatch, .scene-upload { aspect-ratio: 1; border-radius: 5px; border: 1.5px solid transparent; position: relative; overflow: hidden; display: grid; place-items: center; color: #fff; transition: transform var(--transition), border-color var(--transition), box-shadow var(--transition); }
.scene-swatch:hover, .scene-upload:hover { transform: translateY(-1px); border-color: var(--color-indicator); }
.scene-swatch.active { border-color: var(--color-selected); box-shadow: 0 0 0 2px color-mix(in srgb, var(--color-selected) 32%, transparent); }
.scene-swatch.active::after { content: '✓'; position: absolute; right: 3px; bottom: 1px; font-size: 9px; color: #fff; text-shadow: 0 1px 2px rgba(0,0,0,.65); }
.scene-upload { border: 1.5px dashed var(--border-strong); background: var(--surface-panel-2); color: var(--text-muted); }
.scene-upload:hover { color: var(--color-primary); border-color: var(--color-primary); }
.scene-divider { height: 1px; background: var(--border-color); margin: 12px 0 6px; flex: 0 0 auto; }
.side-margin-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 6px 10px; padding: 6px 2px 8px; flex: 0 0 auto; }
.side-margin-item { display: flex; flex-direction: column; gap: 4px; }
.side-margin-item label { display: flex; align-items: center; justify-content: space-between; font-size: 10px; color: var(--text-muted); }
.side-margin-item label .font-data { font-size: 9px; color: var(--color-primary); }
.side-margin-item input[type='range'] { width: 100%; height: 4px; accent-color: var(--color-selected); }
.radius-control { display: flex; align-items: center; gap: 6px; }
.radius-control input[type='range'] { flex: 1; min-width: 0; }
.radius-icon { color: var(--text-muted); flex: 0 0 auto; }
.crop-details { border-top: 1px solid var(--border-color); margin-top: 6px; padding-top: 6px; flex: 0 0 auto; }
.crop-head { width: 100%; display: flex; align-items: center; justify-content: space-between; font-size: 11px; font-weight: 600; color: var(--text-strong); padding: 4px 2px; }
.crop-head svg { color: var(--text-muted); transition: transform var(--transition); }
.crop-head svg.open { transform: rotate(180deg); }
.crop-subhead { font-size: 10px; color: var(--text-muted); padding: 4px 2px 2px; }
.color-picker { position: absolute; left: 0; right: 0; top: calc(100% + 6px); z-index: 40; padding: 10px; border-radius: 10px; background: var(--surface-panel); border: 1px solid var(--border-color); box-shadow: var(--shadow-panel); }
.cp-close { position: absolute; right: 5px; top: 3px; color: var(--text-muted); font-size: 15px; line-height: 1; }
.cp-close:hover { color: var(--text-strong); }
.cp-sv { position: relative; height: 96px; border-radius: 6px; cursor: crosshair; border: 1px solid var(--border-color); touch-action: none; }
.cp-cursor { position: absolute; width: 10px; height: 10px; border-radius: 50%; border: 2px solid #fff; box-shadow: 0 0 0 1px rgba(0,0,0,.45); transform: translate(-50%, -50%); pointer-events: none; }
.cp-hue { width: 100%; height: 10px; margin: 10px 0; accent-color: var(--color-selected); cursor: pointer; }
.cp-actions { display: flex; gap: 6px; }
.cp-hex { flex: 1; min-width: 0; padding: 5px 7px; border-radius: 5px; border: 1px solid var(--border-color); background: var(--surface-panel-2); color: var(--text-base); font-size: 10px; font-family: var(--font-data); }
.cp-add { padding: 5px 10px; border-radius: 5px; background: var(--color-primary); color: var(--text-on-primary); font-size: 10px; font-weight: 600; }
.cp-add:hover { filter: brightness(1.08); }
.cp-gradient { width: 100%; margin-top: 6px; padding: 6px; border-radius: 5px; border: 1px solid var(--border-color); background: var(--surface-panel-2); color: var(--text-base); font-size: 10px; }
.cp-gradient:hover { border-color: var(--color-indicator); color: var(--color-primary); }
.dlg-enter-active, .dlg-leave-active { transition: opacity 180ms ease; }
.dlg-enter-from, .dlg-leave-to { opacity: 0; }
</style>
