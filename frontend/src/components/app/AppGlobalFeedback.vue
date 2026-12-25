<script setup>
import AppIcon from '../AppIcon.vue'
import { lastError, registeredAsset, clearRegistered } from '../../stores/tray.js'
import { collections } from '../../stores/assets.js'

const emit = defineEmits(['navigate'])
</script>

<template>
  <transition name="toast">
    <div v-if="lastError" class="global-error">
      <span class="ge-icon"><AppIcon name="warn" :size="15" /></span>
      <span class="ge-text">{{ lastError }}</span>
      <button class="gt-close" @click="lastError = ''" aria-label="关闭">✕</button>
    </div>
  </transition>
  <transition name="toast">
    <div v-if="registeredAsset" class="global-toast">
      <span class="gt-check"><AppIcon name="check" :size="14" /></span>
      <span class="gt-text">
        <b>录制已归档到「{{ collections.find(c => c.id === registeredAsset.collectionId)?.name }}」</b>
        <em class="font-data selectable">{{ registeredAsset.name }}</em>
      </span>
      <button class="gt-link" @click="emit('navigate', 'library')">去素材库 →</button>
      <button class="gt-close" @click="clearRegistered()" aria-label="关闭">✕</button>
    </div>
  </transition>
</template>

<style scoped>
.global-error { position: fixed; left: 50%; bottom: 22px; transform: translateX(-50%); z-index: 300; display: flex; align-items: center; gap: 10px; max-width: 620px; padding: 11px 14px; border-radius: var(--radius-md); background: var(--surface-panel); border: 1px solid color-mix(in srgb, var(--color-danger) 42%, var(--border-color)); box-shadow: 0 12px 36px rgba(0, 0, 0, 0.24); }
.ge-icon { width: 24px; height: 24px; border-radius: 50%; background: color-mix(in srgb, var(--color-danger) 16%, transparent); color: var(--color-danger); display: grid; place-items: center; flex: 0 0 auto; }
.ge-text { flex: 1; min-width: 0; font-size: 12px; line-height: 1.6; color: var(--text-strong); word-break: break-word; }
.global-toast { position: fixed; right: 18px; bottom: 18px; z-index: 210; display: flex; align-items: center; gap: 10px; max-width: 460px; padding: 12px 14px; border-radius: var(--radius-md); background: var(--surface-panel); border: 1px solid color-mix(in srgb, var(--color-success) 32%, var(--border-color)); box-shadow: 0 12px 36px rgba(0, 0, 0, 0.22); }
.gt-check { width: 24px; height: 24px; border-radius: 50%; background: var(--color-success); color: #fff; display: grid; place-items: center; flex: 0 0 auto; }
.gt-text { flex: 1; min-width: 0; display: flex; flex-direction: column; line-height: 1.45; }
.gt-text b { font-size: 12px; color: var(--text-strong); }
.gt-text em { font-size: 10px; color: var(--text-muted); font-style: normal; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.gt-link { font-size: 11px; font-weight: 600; color: var(--color-selected); white-space: nowrap; }
.gt-link:hover { text-decoration: underline; }
.gt-close { width: 20px; height: 20px; border-radius: 5px; color: var(--text-muted); font-size: 11px; flex: 0 0 auto; }
.gt-close:hover { background: var(--surface-hover); color: var(--color-danger); }
.toast-enter-active, .toast-leave-active { transition: opacity 200ms ease, transform 200ms cubic-bezier(.4,0,.2,1); }
.toast-enter-from, .toast-leave-to { opacity: 0; transform: translateY(14px); }
</style>
