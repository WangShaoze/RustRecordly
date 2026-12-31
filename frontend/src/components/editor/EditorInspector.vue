<script setup>
import AppIcon from '../AppIcon.vue'
import ScrubInput from '../ScrubInput.vue'
import {
  selectedClip, trimClip, changeSpeed, changeVolume, outputDuration,
  cameraShadowStrength, cameraSoftBlur,
} from '../../stores/editor.js'
import { removeOverlay } from '../../stores/overlays.js'
import { fmtDuration } from '../../stores/assets.js'

const props = defineProps({ controller: { type: Object, required: true } })
const {
  selectedOverlay, selectedOverlayKind, selectedCaption, selectedZoom, selectedClipInfo,
  inspectorVisible, zoomAdvanced, zoomMagnitudes, captionFont, captionAlign, captionLines,
  captionPosX, captionPosY, captionSize, captionColor, captionAnimationZh,
  autoZoomStatus, updateOverlayTime, onAnnotationImage, applyZoomPreset, resetZoomAnim,
  deleteZoomClip, deleteAllZoom, regenerateAutoZooms, doSplit, doDuplicate, doMute,
  selectedMediaClip, updateMediaClip,
} = props.controller

/** 摄像头画中画九宫格位置（与悬浮预览、导出合成共用同一套锚点） */
const cameraPositions = [
  { id: 'topLeft', label: '左上' }, { id: 'topCenter', label: '上' }, { id: 'topRight', label: '右上' },
  { id: 'middleLeft', label: '左' }, { id: 'middleCenter', label: '中' }, { id: 'middleRight', label: '右' },
  { id: 'bottomLeft', label: '左下' }, { id: 'bottomCenter', label: '下' }, { id: 'bottomRight', label: '右下' },
]
const cameraShapes = [
  { id: 'round', label: '圆角' }, { id: 'rect', label: '直角' }, { id: 'circle', label: '圆形' },
]
const cameraModes = [
  { id: 'standard', label: '标准' }, { id: 'soft', label: '柔和模糊' }, { id: 'hidden', label: '隐藏' },
]
function setCameraScale(clip, value) {
  const next = Number(value) || 1
  const previous = cameraNumber(clip.scale, 1) || 1
  const patch = { scale: next }
  // 画框一旦有显式宽高就会覆盖 scale，这里按同一比例同步宽高，“大小”滑杆才真正生效
  const width = cameraNumber(clip.boxWidth, 0)
  const height = cameraNumber(clip.boxHeight, 0)
  if (width > 0) patch.boxWidth = Math.min(0.95, Math.max(0.05, width * next / previous))
  if (height > 0) patch.boxHeight = Math.min(0.95, Math.max(0.05, height * next / previous))
  updateMediaClip(clip.id, patch)
}
function cameraNumber(value, fallback) {
  const number = Number(value)
  return Number.isFinite(number) ? number : fallback
}
/** 九宫格锚点与自由坐标互斥：点锚点会清掉自由坐标 */
function setCameraAnchor(clip, position) {
  updateMediaClip(clip.id, { position, x: null, y: null })
}
function setCameraAxis(clip, axis, percent) {
  const patch = { x: cameraNumber(clip.x, 0.5), y: cameraNumber(clip.y, 0.5) }
  patch[axis] = Math.min(1, Math.max(0, Number(percent) / 100))
  updateMediaClip(clip.id, patch)
}
function setCameraBox(clip, axis, percent) {
  const patch = {
    boxWidth: cameraNumber(clip.boxWidth, 0.18),
    boxHeight: cameraNumber(clip.boxHeight, 0.26),
  }
  patch[axis] = Math.min(0.95, Math.max(0.05, Number(percent) / 100))
  updateMediaClip(clip.id, patch)
}
</script>

<template>
  <aside class="inspector">
    <div class="inspector-head">
      <span class="section-title">{{ selectedOverlayKind === 'zoom' ? '缩放' : selectedOverlayKind === 'caption' ? '字幕' : '属性' }}</span>
      <div class="inspector-head-actions">
        <button v-if="selectedOverlayKind === 'zoom'" class="adv-toggle" :class="{ on: zoomAdvanced }" @click="zoomAdvanced = !zoomAdvanced" role="switch" :aria-checked="zoomAdvanced">
          <span class="adv-track"><span class="adv-knob"></span></span>
          <span class="adv-text">高级</span>
        </button>
        <button class="inspector-hide" title="隐藏属性面板" @click="inspectorVisible = false"><AppIcon name="chevronRight" :size="14" /></button>
      </div>
    </div>

    <template v-if="selectedOverlayKind === 'caption' && selectedCaption">
      <div class="inspector-section">
        <div class="insp-section-title">文本</div>
        <textarea class="input caption-textarea" v-model="selectedCaption.text" rows="3"></textarea>
      </div>
      <div class="inspector-section">
        <div class="insp-section-title">样式</div>
        <div class="prop-grid">
          <div class="prop"><label>字体</label><select class="input" v-model="captionFont"><option>微软雅黑</option><option>宋体</option><option>黑体</option><option>Rajdhani</option><option>Share Tech Mono</option></select></div>
          <div class="prop"><label>字号</label><ScrubInput v-model="captionSize" :min="8" :max="120" /></div>
          <div class="prop">
            <label>颜色</label>
            <div class="color-field">
              <span class="color-swatch" :style="{ background: captionColor }"></span>
              <span class="font-data">{{ captionColor }}</span>
              <input type="color" v-model="captionColor" class="color-native" title="选择颜色" />
            </div>
          </div>
          <div class="prop"><label>对齐</label><select class="input" v-model="captionAlign"><option>居中</option><option>左对齐</option><option>右对齐</option></select></div>
          <div class="prop prop-full"><label>行数 <span class="font-data">{{ captionLines }}</span></label><input type="range" v-model.number="captionLines" min="1" max="6" /></div>
        </div>
      </div>
      <div class="inspector-section">
        <div class="insp-section-title">时间</div>
        <div class="prop-grid">
          <div class="prop"><label>入点 (秒)</label><input class="input font-data" type="number" step="0.1" min="0" :value="Number(selectedCaption.start.toFixed(2))" @change="updateOverlayTime(selectedCaption,'start',$event.target.value)" /></div>
          <div class="prop"><label>时长 (秒)</label><input class="input font-data" type="number" step="0.1" min="0" :value="Number((selectedCaption.end-selectedCaption.start).toFixed(2))" @change="updateOverlayTime(selectedCaption,'end',selectedCaption.start+Number($event.target.value))" /></div>
        </div>
      </div>
      <div class="inspector-section">
        <div class="insp-section-title">动画</div>
        <select class="input caption-animation" v-model="captionAnimationZh">
          <option>关闭</option><option>淡入淡出</option><option>上升</option><option>弹出</option>
        </select>
      </div>
      <div class="inspector-section">
        <div class="insp-section-title">位置</div>
        <div class="prop-grid">
          <div class="prop"><label>X</label><ScrubInput v-model="captionPosX" :min="0" :max="100" /></div>
          <div class="prop"><label>Y</label><ScrubInput v-model="captionPosY" :min="0" :max="100" /></div>
        </div>
      </div>
      <div class="inspector-section">
        <button class="mini-action" @click="removeOverlay(selectedCaption.id)">删除字幕</button>
      </div>
    </template>

    <template v-else-if="selectedOverlayKind === 'zoom' && selectedZoom">
      <div class="inspector-section">
        <div class="insp-section-title">模式</div>
        <div class="seg-row">
          <button class="mini-action" :class="{ on: (selectedZoom.mode || '自动') === '自动' }" @click="selectedZoom.mode = '自动'">自动</button>
          <button class="mini-action" :class="{ on: selectedZoom.mode === '手动' }" @click="selectedZoom.mode = '手动'">手动</button>
        </div>
        <div v-if="selectedZoom.mode === '手动'" class="prop seg-manual">
          <label>自定义倍率</label>
          <ScrubInput v-model="selectedZoom.amount" :min="1" :max="5" :step="0.05" :precision="2" />
        </div>
      </div>
      <div class="inspector-section">
        <div class="insp-section-title">幅度</div>
        <div class="seg-grid">
          <button v-for="m in zoomMagnitudes" :key="m.value" class="mini-action font-data" :class="{ on: Math.abs((selectedZoom.amount || 1.25) - m.value) < 0.001 }" @click="selectedZoom.amount = m.value">{{ m.label }}</button>
        </div>
      </div>
      <div class="inspector-section">
        <div class="insp-section-title">预设</div>
        <div class="seg-row">
          <button class="mini-action" :class="{ on: selectedZoom.preset === '专注' }" @click="applyZoomPreset('专注')">专注</button>
          <button class="mini-action" :class="{ on: selectedZoom.preset === '电影感' }" @click="applyZoomPreset('电影感')">电影感</button>
        </div>
      </div>
      <div v-if="zoomAdvanced" class="inspector-section">
        <div class="insp-section-title seg-title">
          <span>动画</span>
          <button class="mini-link" @click="resetZoomAnim">重置</button>
        </div>
        <div class="scene-row">
          <span>经典动画</span>
          <button class="adv-toggle mini" :class="{ on: selectedZoom.classicAnim }" @click="selectedZoom.classicAnim = !selectedZoom.classicAnim" role="switch" :aria-checked="selectedZoom.classicAnim"><span class="adv-track"><span class="adv-knob"></span></span></button>
        </div>
      </div>
      <div class="inspector-section">
        <div class="insp-section-title">时间 / 焦点</div>
        <div class="prop-grid">
          <div class="prop"><label>入点 (秒)</label><input class="input font-data" type="number" step="0.1" min="0" :value="Number(selectedZoom.start.toFixed(2))" @change="updateOverlayTime(selectedZoom,'start',$event.target.value)" /></div>
          <div class="prop"><label>出点 (秒)</label><input class="input font-data" type="number" step="0.1" min="0" :value="Number(selectedZoom.end.toFixed(2))" @change="updateOverlayTime(selectedZoom,'end',$event.target.value)" /></div>
          <div class="prop"><label>焦点 X</label><ScrubInput v-model="selectedZoom.focusX" :min="0" :max="1" :step="0.05" :precision="3" /></div>
          <div class="prop"><label>焦点 Y</label><ScrubInput v-model="selectedZoom.focusY" :min="0" :max="1" :step="0.05" :precision="3" /></div>
        </div>
      </div>
      <div class="inspector-section">
        <button class="mini-action wide" @click="regenerateAutoZooms(true)">按点击重新生成自动缩放</button>
        <div v-if="autoZoomStatus" class="auto-zoom-status font-data">{{ autoZoomStatus }}</div>
        <div class="prop-actions">
          <button class="mini-action" @click="deleteZoomClip">删除缩放</button>
          <button class="mini-action" @click="deleteAllZoom">删除所有缩放</button>
        </div>
      </div>
    </template>

    <template v-else-if="selectedOverlayKind === 'annotation' && selectedOverlay">
      <div class="inspector-section">
        <div class="insp-section-title">内容</div>
        <textarea v-if="selectedOverlay.type === 'text'" class="input ov-textarea" v-model="selectedOverlay.text" rows="2"></textarea>
        <label v-if="selectedOverlay.type === 'image'" class="tool-file block">选择图片<input type="file" accept="image/*" @change="onAnnotationImage($event, selectedOverlay)" /></label>
        <div v-if="selectedOverlay.type === 'arrow'" class="prop"><label>方向</label><select class="input font-data" v-model="selectedOverlay.direction"><option value="right">右</option><option value="left">左</option><option value="up">上</option><option value="down">下</option></select></div>
      </div>
      <div class="inspector-section">
        <div class="insp-section-title">时间</div>
        <div class="prop-grid">
          <div class="prop"><label>开始 (秒)</label><input class="input font-data" type="number" step="0.1" min="0" :value="Number(selectedOverlay.start.toFixed(2))" @change="updateOverlayTime(selectedOverlay,'start',$event.target.value)" /></div>
          <div class="prop"><label>结束 (秒)</label><input class="input font-data" type="number" step="0.1" min="0" :value="Number(selectedOverlay.end.toFixed(2))" @change="updateOverlayTime(selectedOverlay,'end',$event.target.value)" /></div>
        </div>
      </div>
      <div class="inspector-section">
        <div class="insp-section-title">位置与样式</div>
        <div class="prop-grid">
          <div class="prop"><label>X (0-1)</label><input class="input font-data" type="number" step="0.02" min="0" max="1" v-model.number="selectedOverlay.x" /></div>
          <div class="prop"><label>Y (0-1)</label><input class="input font-data" type="number" step="0.02" min="0" max="1" v-model.number="selectedOverlay.y" /></div>
          <div class="prop"><label>宽度</label><input class="input font-data" type="number" step="0.02" min="0.05" max="1" v-model.number="selectedOverlay.w" /></div>
          <div class="prop"><label>高度</label><input class="input font-data" type="number" step="0.02" min="0.02" max="1" v-model.number="selectedOverlay.h" /></div>
          <div class="prop" v-if="selectedOverlay.type !== 'image' && selectedOverlay.type !== 'blur'"><label>颜色</label><input class="input color-input" type="color" v-model="selectedOverlay.color" /></div>
          <div class="prop" v-if="selectedOverlay.type === 'text'"><label>字号</label><input class="input font-data" type="number" min="12" max="120" v-model.number="selectedOverlay.fontSize" /></div>
          <div class="prop" v-if="selectedOverlay.type === 'blur'"><label>遮挡方式</label>
            <select class="input font-data" v-model="selectedOverlay.maskStyle">
              <option value="blur">模糊</option><option value="pixelate">像素化</option><option value="solid">纯色</option>
            </select>
          </div>
          <div class="prop" v-if="selectedOverlay.type === 'blur'">
            <label>强度 {{ Number(selectedOverlay.blurStrength) || 12 }}</label>
            <input class="input" type="range" min="4" max="40" step="4" v-model.number="selectedOverlay.blurStrength" />
          </div>
        </div>
      </div>
      <div class="inspector-section"><button class="mini-action" @click="removeOverlay(selectedOverlay.id)">删除标注</button></div>
    </template>

    <template v-else-if="selectedMediaClip && selectedMediaClip.kind === 'camera'">
      <div class="inspector-clipname font-data">摄像头画面（可在预览中拖到场景任意位置）</div>
      <div class="inspector-section">
        <div class="insp-section-title">画面</div>
        <div class="seg-row">
          <button v-for="m in cameraModes" :key="m.id" class="mini-action"
            :class="{ on: (selectedMediaClip.frameStyle || 'standard') === m.id }"
            @click="updateMediaClip(selectedMediaClip.id, { frameStyle: m.id })">{{ m.label }}</button>
        </div>
      </div>
      <div class="inspector-section">
        <div class="insp-section-title">位置</div>
        <div class="pip-grid">
          <button v-for="p in cameraPositions" :key="p.id" class="pip-cell"
            :class="{ active: !(Number.isFinite(selectedMediaClip.x) && Number.isFinite(selectedMediaClip.y)) && (selectedMediaClip.position || 'bottomRight') === p.id }" :title="p.label"
            @click="setCameraAnchor(selectedMediaClip, p.id)">{{ p.label }}</button>
        </div>
      </div>
      <div class="inspector-section">
        <div class="insp-section-title">自由位置
          <span class="font-data">{{ Math.round(cameraNumber(selectedMediaClip.x, 0.5) * 100) }}% / {{ Math.round(cameraNumber(selectedMediaClip.y, 0.5) * 100) }}%</span>
        </div>
        <div class="scene-row"><span>水平</span>
          <input type="range" min="0" max="100" :value="Math.round(cameraNumber(selectedMediaClip.x, 0.5) * 100)"
            @input="setCameraAxis(selectedMediaClip, 'x', $event.target.value)" />
        </div>
        <div class="scene-row"><span>垂直</span>
          <input type="range" min="0" max="100" :value="Math.round(cameraNumber(selectedMediaClip.y, 0.5) * 100)"
            @input="setCameraAxis(selectedMediaClip, 'y', $event.target.value)" />
        </div>
      </div>
      <div class="inspector-section">
        <div class="insp-section-title">画框
          <span class="font-data">{{ Math.round(cameraNumber(selectedMediaClip.boxWidth, 0.18) * 100) }} × {{ Math.round(cameraNumber(selectedMediaClip.boxHeight, 0.26) * 100) }}%</span>
        </div>
        <div class="scene-row"><span>宽度</span>
          <input type="range" min="5" max="95" :value="Math.round(cameraNumber(selectedMediaClip.boxWidth, 0.18) * 100)"
            @input="setCameraBox(selectedMediaClip, 'boxWidth', $event.target.value)" />
        </div>
        <div class="scene-row"><span>高度</span>
          <input type="range" min="5" max="95" :value="Math.round(cameraNumber(selectedMediaClip.boxHeight, 0.26) * 100)"
            @input="setCameraBox(selectedMediaClip, 'boxHeight', $event.target.value)" />
        </div>
      </div>
      <div class="inspector-section">
        <div class="insp-section-title">形状</div>
        <div class="seg-row">
          <button v-for="s in cameraShapes" :key="s.id" class="mini-action"
            :class="{ on: (selectedMediaClip.shape || 'round') === s.id }"
            @click="updateMediaClip(selectedMediaClip.id, { shape: s.id })">{{ s.label }}</button>
        </div>
      </div>
      <div class="inspector-section">
        <div class="insp-section-title">外观</div>
        <div class="scene-row"><span>边距</span>
          <input type="range" min="0" max="20" :value="Math.round(cameraNumber(selectedMediaClip.margin, 0.04) * 100)"
            @input="updateMediaClip(selectedMediaClip.id, { margin: Number($event.target.value) / 100 })" />
        </div>
        <div class="scene-row"><span>圆角</span>
          <input type="range" min="0" max="50" :value="Math.round(cameraNumber(selectedMediaClip.cornerRadius, 0.14) * 100)"
            @input="updateMediaClip(selectedMediaClip.id, { cornerRadius: Number($event.target.value) / 100 })" />
        </div>
        <div class="scene-row"><span>阴影 {{ Math.round(cameraShadowStrength(selectedMediaClip.shadow) * 100) }}%</span>
          <input type="range" min="0" max="100" :value="Math.round(cameraShadowStrength(selectedMediaClip.shadow) * 100)"
            @input="updateMediaClip(selectedMediaClip.id, { shadow: Number($event.target.value) / 100 })" />
        </div>
        <div v-if="selectedMediaClip.frameStyle === 'soft'" class="scene-row"><span>柔糊强度 {{ Math.round(cameraSoftBlur(selectedMediaClip.softBlur) * 100) }}%</span>
          <input type="range" min="0" max="100" :value="Math.round(cameraSoftBlur(selectedMediaClip.softBlur) * 100)"
            @input="updateMediaClip(selectedMediaClip.id, { softBlur: Number($event.target.value) / 100 })" />
        </div>
        <div class="scene-row"><span>镜像</span>
          <button class="adv-toggle mini" :class="{ on: !!selectedMediaClip.mirror }" @click="updateMediaClip(selectedMediaClip.id, { mirror: !selectedMediaClip.mirror })" role="switch" :aria-checked="!!selectedMediaClip.mirror"><span class="adv-track"><span class="adv-knob"></span></span></button>
        </div>
        <div class="scene-row"><span>随缩放变化</span>
          <button class="adv-toggle mini" :class="{ on: !!selectedMediaClip.followZoom }" @click="updateMediaClip(selectedMediaClip.id, { followZoom: !selectedMediaClip.followZoom })" role="switch" :aria-checked="!!selectedMediaClip.followZoom"><span class="adv-track"><span class="adv-knob"></span></span></button>
        </div>
      </div>
      <div class="inspector-section">
        <div class="insp-section-title">大小 <span class="font-data">{{ Math.round((Number(selectedMediaClip.scale) || 1) * 100) }}%</span></div>
        <input type="range" min="0.6" max="1.8" step="0.05" :value="Number(selectedMediaClip.scale) || 1"
          @input="setCameraScale(selectedMediaClip, $event.target.value)" />
      </div>
      <div class="inspector-section">
        <div class="insp-section-title">时间</div>
        <div class="prop-grid">
          <div class="prop"><label>入点 (秒)</label><input class="input font-data" type="number" step="0.1" min="0"
            :value="Number(selectedMediaClip.trimStart.toFixed(2))"
            @change="updateMediaClip(selectedMediaClip.id, { trimStart: Number($event.target.value) })" /></div>
          <div class="prop"><label>出点 (秒)</label><input class="input font-data" type="number" step="0.1" min="0"
            :value="Number(selectedMediaClip.trimEnd.toFixed(2))"
            @change="updateMediaClip(selectedMediaClip.id, { trimEnd: Number($event.target.value) })" /></div>
        </div>
      </div>
    </template>

    <template v-else-if="selectedMediaClip && selectedMediaClip.kind === 'audio'">
      <div class="inspector-clipname font-data">{{ selectedMediaClip.name || '音频轨' }}</div>
      <div class="inspector-section">
        <div class="insp-section-title">音量 <span class="font-data">{{ Math.round((selectedMediaClip.volume ?? 1) * 100) }}%</span></div>
        <input type="range" min="0" max="2" step="0.05" :value="selectedMediaClip.volume ?? 1"
          @input="updateMediaClip(selectedMediaClip.id, { volume: Number($event.target.value) })" />
        <div class="prop-actions">
          <button class="mini-action" :class="{ on: selectedMediaClip.muted }"
            @click="updateMediaClip(selectedMediaClip.id, { muted: !selectedMediaClip.muted })">
            {{ selectedMediaClip.muted ? '取消静音' : '静音' }}
          </button>
        </div>
      </div>
      <div class="inspector-section">
        <div class="insp-section-title">时间</div>
        <div class="prop-grid">
          <div class="prop"><label>入点 (秒)</label><input class="input font-data" type="number" step="0.1" min="0"
            :value="Number(selectedMediaClip.trimStart.toFixed(2))"
            @change="updateMediaClip(selectedMediaClip.id, { trimStart: Number($event.target.value) })" /></div>
          <div class="prop"><label>出点 (秒)</label><input class="input font-data" type="number" step="0.1" min="0"
            :value="Number(selectedMediaClip.trimEnd.toFixed(2))"
            @change="updateMediaClip(selectedMediaClip.id, { trimEnd: Number($event.target.value) })" /></div>
        </div>
      </div>
    </template>

    <template v-else-if="selectedClipInfo">
      <div class="inspector-clipname font-data">{{ selectedClipInfo.label }}</div>
      <div class="inspector-section">
        <div class="insp-section-title">时间</div>
        <div class="prop-grid">
          <div class="prop"><label>入点 (秒)</label><input class="input font-data" type="number" step="0.1" min="0" :max="selectedClipInfo.clip.duration" :value="Number(selectedClipInfo.clip.trimStart.toFixed(2))" @change="trimClip(selectedClipInfo.clip.id,'start',Number($event.target.value))" /></div>
          <div class="prop"><label>出点 (秒)</label><input class="input font-data" type="number" step="0.1" min="0" :max="selectedClipInfo.clip.duration" :value="Number(selectedClipInfo.clip.trimEnd.toFixed(2))" @change="trimClip(selectedClipInfo.clip.id,'end',Number($event.target.value))" /></div>
          <div class="prop"><label>速度</label><input class="input font-data" type="number" step="0.25" min="0.25" max="4" :value="selectedClipInfo.clip.speed" @change="changeSpeed(selectedClipInfo.clip.id, Number($event.target.value))" /></div>
          <div class="prop"><label>时长</label><input class="input font-data" :value="fmtDuration(outputDuration(selectedClipInfo.clip))" readonly /></div>
        </div>
        <div class="prop-actions">
          <button class="mini-action" @click="doSplit">分割</button>
          <button class="mini-action" @click="doDuplicate">复制</button>
          <button class="mini-action" :class="{ on: selectedClip?.muted }" @click="doMute">{{ selectedClip?.muted ? '取消静音' : '静音' }}</button>
        </div>
      </div>
      <div class="inspector-section">
        <div class="insp-section-title">媒体信息</div>
        <div class="prop-grid">
          <div class="prop"><label>分辨率</label><input class="input font-data" :value="`${selectedClipInfo.clip.width || '?'} × ${selectedClipInfo.clip.height || '?'}`" readonly /></div>
          <div class="prop"><label>音轨</label><input class="input font-data" :value="selectedClipInfo.clip.hasAudio ? '有' : '无'" readonly /></div>
          <div class="prop"><label>音量 (0-2)</label><input class="input font-data" type="number" step="0.05" min="0" max="2" :value="selectedClipInfo.clip.volume ?? 1" @change="changeVolume(selectedClipInfo.clip.id, Number($event.target.value))" /></div>
        </div>
      </div>
    </template>
    <div v-else class="inspector-empty">选择一个片段 / 字幕 / 缩放以查看属性</div>
  </aside>
</template>

<style scoped>
.inspector { background: var(--surface-panel); border-left: 1px solid var(--border-color); display: flex; flex-direction: column; overflow-y: auto; }
.inspector-head { display: flex; align-items: center; justify-content: space-between; padding: 14px 15px 10px; }
.inspector-head .section-title { font-size: 16px; }
.inspector-clipname { font-size: 11px; color: var(--text-muted); padding: 0 15px 12px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.inspector-section { padding: 12px 15px; border-top: 1px solid var(--border-color); }
.insp-section-title { font-size: 11px; font-weight: 700; color: var(--text-strong); margin-bottom: 10px; }
.prop-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(82px, 1fr)); gap: 9px; }
.prop label { display: block; font-size: 9px; color: var(--text-muted); margin-bottom: 4px; }
.prop .input { padding: 6px 8px; font-size: 11px; }
.prop-actions { display: flex; gap: 5px; margin-top: 10px; }
.pip-grid { display: grid; grid-template-columns: repeat(3, 1fr); gap: 5px; }
.pip-cell { height: 26px; border-radius: 5px; border: 1px solid var(--border-color); background: var(--surface-panel-2); color: var(--text-base); font-size: 10px; transition: all var(--transition); }
.pip-cell:hover { border-color: var(--color-indicator); color: var(--color-primary); }
.pip-cell.active { border-color: var(--color-indicator); color: var(--color-primary); background: var(--surface-active); }
.mini-action { flex: 1; padding: 5px 4px; border-radius: 5px; border: 1px solid var(--border-color); background: var(--surface-panel-2); color: var(--text-base); font-size: 10px; transition: all var(--transition); }
.mini-action:hover:not(:disabled) { border-color: var(--color-indicator); color: var(--color-primary); }
.mini-action.on { border-color: var(--color-indicator); color: var(--color-primary); background: var(--surface-active); }
.inspector-empty { padding: 30px 15px; text-align: center; color: var(--text-muted); font-size: 11px; }
/* 摄像头滑块与开关共用 scene-row：滑块占满剩余宽度，不挤压左侧标签 */
.scene-row input[type='range'] { flex: 1 1 auto; min-width: 0; margin-left: 10px; height: 4px; accent-color: var(--color-selected); }
.inspector-head-actions { display: flex; align-items: center; gap: 6px; }
.inspector-hide { color: var(--text-muted); display: grid; place-items: center; padding: 2px; }
.inspector-hide:hover { color: var(--color-primary); }
.caption-textarea, .ov-textarea { width: 100%; min-height: 52px; resize: vertical; line-height: 1.5; }
.color-input { padding: 2px 4px; height: 30px; cursor: pointer; }
.prop select.input { width: 100%; appearance: auto; }
.prop-full { grid-column: 1 / -1; }
.prop-full input[type='range'] { width: 100%; height: 4px; accent-color: var(--color-selected); }
.caption-animation { width: 100%; appearance: auto; }
.color-field { position: relative; display: flex; align-items: center; gap: 6px; padding: 5px 7px; border-radius: var(--radius-sm); border: 1px solid var(--border-color); background: var(--surface-panel); color: var(--text-base); font-size: 10px; cursor: pointer; }
.color-field:hover { border-color: var(--color-indicator); }
.color-swatch { width: 14px; height: 14px; border-radius: 4px; border: 1px solid var(--border-color); flex: 0 0 auto; }
.color-native { position: absolute; inset: 0; width: 100%; height: 100%; opacity: 0; cursor: pointer; border: none; padding: 0; }
/* 缩放面板复用与其它属性区一致的 mini-action 按钮，不再单独一套大号胶囊样式 */
.seg-row { display: flex; gap: 5px; }
.seg-grid { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 5px; }
.seg-title { display: flex; align-items: center; justify-content: space-between; }
.seg-manual { margin-top: 9px; }
.mini-link { font-size: 10px; color: var(--color-primary); }
.mini-link:hover { text-decoration: underline; }
.mini-action.wide { width: 100%; margin-bottom: 8px; }
.auto-zoom-status { font-size: 10px; line-height: 1.45; color: var(--text-muted); margin-top: 6px; }
@media (max-width: 940px) { .inspector { display: none; } }
</style>
