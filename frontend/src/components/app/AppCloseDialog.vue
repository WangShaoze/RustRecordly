<script setup>
import AppIcon from '../AppIcon.vue'
import { recState } from '../../stores/tray.js'

defineProps({ modelValue: { type: Boolean, required: true } })
const emit = defineEmits(['update:modelValue', 'keep-in-tray', 'exit'])
</script>

<template>
  <transition name="pop">
    <div v-if="modelValue" class="close-dialog-mask" @click.self="emit('update:modelValue', false)">
      <div class="close-dialog card">
        <span class="cd-icon"><AppIcon name="warn" :size="22" /></span>
        <h3>关闭 Recordly</h3>
        <p>
          关闭主窗口后，你希望程序继续留在系统托盘，还是完全退出？
          <template v-if="recState === 'recording'"><br />当前正在录制，退出会先保存视频文件。</template>
        </p>
        <div class="cd-actions">
          <button class="btn btn-primary" @click="emit('keep-in-tray')">保留托盘程序</button>
          <button class="btn btn-ghost" @click="emit('exit')">直接退出</button>
          <button class="btn btn-ghost" @click="emit('update:modelValue', false)">取消</button>
        </div>
      </div>
    </div>
  </transition>
</template>

<style scoped>
.close-dialog-mask { position: fixed; inset: 0; z-index: 500; display: grid; place-items: center; background: rgba(4, 8, 18, 0.55); backdrop-filter: blur(3px); }
.close-dialog { width: 400px; max-width: calc(100vw - 40px); padding: 24px; display: flex; flex-direction: column; align-items: center; gap: 10px; text-align: center; }
.cd-icon { width: 44px; height: 44px; border-radius: 12px; display: grid; place-items: center; background: color-mix(in srgb, var(--color-primary) 13%, transparent); color: var(--color-primary); }
.close-dialog h3 { margin: 0; font-size: 18px; color: var(--text-strong); }
.close-dialog p { margin: 0; font-size: 12px; color: var(--text-muted); line-height: 1.7; }
.cd-actions { display: flex; gap: 8px; flex-wrap: wrap; justify-content: center; margin-top: 8px; }
.pop-enter-active, .pop-leave-active { transition: all 160ms ease; }
.pop-enter-from, .pop-leave-to { opacity: 0; transform: translateY(8px); }
</style>
