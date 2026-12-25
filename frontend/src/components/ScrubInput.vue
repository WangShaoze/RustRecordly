<script setup>
import { computed } from 'vue'

// 数值输入框：在框内按住左键上下拖动即可增减数值（上增下减），也可直接输入
const props = defineProps({
  modelValue: { type: Number, required: true },
  min: { type: Number, default: 0 },
  max: { type: Number, default: 100 },
  step: { type: Number, default: 1 },
  // 显示精度：只影响输入框里看到的小数位，不改变实际存储值
  precision: { type: Number, default: null },
})
const emit = defineEmits(['update:modelValue'])

const display = computed(() => (
  props.precision == null ? props.modelValue : Number(props.modelValue).toFixed(props.precision)
))

let dragging = false
let startY = 0
let startVal = 0

function onMouseDown(e) {
  if (e.button !== 0) return
  dragging = true
  startY = e.clientY
  startVal = Number(props.modelValue) || 0
  document.body.style.userSelect = 'none'
  window.addEventListener('mousemove', onMouseMove)
  window.addEventListener('mouseup', onMouseUp)
}
function onMouseMove(e) {
  if (!dragging) return
  const delta = Math.round((startY - e.clientY) / 4) * props.step
  const next = Math.max(props.min, Math.min(props.max, startVal + delta))
  emit('update:modelValue', next)
}
function onMouseUp() {
  if (!dragging) return
  dragging = false
  document.body.style.userSelect = ''
  window.removeEventListener('mousemove', onMouseMove)
  window.removeEventListener('mouseup', onMouseUp)
}
function onInput(e) {
  const n = Number(e.target.value)
  if (!Number.isNaN(n)) emit('update:modelValue', Math.max(props.min, Math.min(props.max, n)))
}
</script>

<template>
  <input
    class="input font-data scrub-input"
    type="text"
    :value="display"
    @mousedown="onMouseDown"
    @input="onInput"
  />
</template>

<style scoped>
.scrub-input { cursor: ns-resize; }
</style>
