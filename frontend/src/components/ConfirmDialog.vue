<script setup>
import AppIcon from './AppIcon.vue'

/**
 * 通用二次确认弹窗（用于删除项目/素材等不可逆操作）
 */
defineProps({
  visible: { type: Boolean, default: false },
  title: { type: String, default: '确认删除' },
  message: { type: String, default: '' },
  detail: { type: String, default: '' },
  confirmText: { type: String, default: '删除' },
})
const emit = defineEmits(['confirm', 'cancel'])
</script>

<template>
  <transition name="dlg">
    <div v-if="visible" class="dlg-overlay" @click.self="emit('cancel')">
      <div class="dlg card" role="alertdialog" aria-modal="true">
        <div class="dlg-head">
          <span class="dlg-icon"><AppIcon name="trash" :size="18" /></span>
          <div class="dlg-head-text">
            <h2 class="section-title">{{ title }}</h2>
            <p v-if="detail" class="dlg-sub">{{ detail }}</p>
          </div>
        </div>
        <div class="dlg-body">
          <p class="dlg-msg">{{ message }}</p>
          <slot />
        </div>
        <div class="dlg-foot">
          <button class="btn btn-ghost" @click="emit('cancel')">取消</button>
          <button class="btn btn-danger" @click="emit('confirm')">{{ confirmText }}</button>
        </div>
      </div>
    </div>
  </transition>
</template>

<style scoped>
.dlg-overlay {
  position: fixed;
  inset: 0;
  z-index: 120;
  background: var(--backdrop);
  backdrop-filter: blur(3px);
  display: grid;
  place-items: center;
  padding: 24px;
}
.dlg {
  width: min(420px, 100%);
  display: flex;
  flex-direction: column;
  overflow: hidden;
  box-shadow: 0 24px 70px rgba(0, 0, 0, 0.35);
}
.dlg-head { display: flex; align-items: flex-start; gap: 12px; padding: 18px 20px 14px; border-bottom: 1px solid var(--border-color); }
.dlg-icon { width: 34px; height: 34px; border-radius: 9px; flex: 0 0 auto; display: grid; place-items: center; background: color-mix(in srgb, var(--color-danger) 14%, transparent); color: var(--color-danger); }
.dlg-head-text .section-title { font-size: 17px; color: var(--text-strong); }
.dlg-sub { font-size: 11px; color: var(--text-muted); margin-top: 3px; }
.dlg-body { padding: 18px 20px; }
.dlg-msg { font-size: 12px; line-height: 1.7; color: var(--text-base); white-space: pre-line; word-break: break-word; }
.dlg-foot { display: flex; justify-content: flex-end; gap: 9px; padding: 13px 20px; border-top: 1px solid var(--border-color); background: var(--surface-panel-2); }

.dlg-enter-active, .dlg-leave-active { transition: opacity 180ms ease; }
.dlg-enter-active .dlg, .dlg-leave-active .dlg { transition: transform 180ms cubic-bezier(0.4, 0, 0.2, 1); }
.dlg-enter-from, .dlg-leave-to { opacity: 0; }
.dlg-enter-from .dlg, .dlg-leave-to .dlg { transform: translateY(14px) scale(0.97); }
</style>
