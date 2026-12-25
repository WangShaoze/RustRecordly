<script setup>
import AppIcon from '../AppIcon.vue'
import WindowControls from '../WindowControls.vue'

defineProps({ ffmpegStatus: { type: Object, default: null } })
</script>

<template>
  <header class="titlebar">
    <div class="titlebar-left" data-tauri-drag-region>
      <div class="brand" data-tauri-drag-region>
        <span class="brand-mark">
          <AppIcon name="record" :size="17" />
        </span>
        <span class="brand-name font-heading">Recordly</span>
        <span class="brand-tag font-data">RUST EDITION</span>
      </div>
    </div>
    <div class="titlebar-drag" data-tauri-drag-region></div>
    <div class="titlebar-right">
      <span
        class="env-chip"
        :class="{ bad: ffmpegStatus && !ffmpegStatus.found }"
        :title="ffmpegStatus?.error || ffmpegStatus?.version || '正在检测 FFmpeg'"
      >
        <i class="dot-ok" :class="{ 'dot-bad': ffmpegStatus && !ffmpegStatus.found }"></i>
        {{ ffmpegStatus ? (ffmpegStatus.found ? 'FFmpeg 就绪' : 'FFmpeg 异常') : '检测中' }}
      </span>
      <WindowControls />
    </div>
  </header>
</template>

<style scoped>
.titlebar { height: 44px; flex: 0 0 44px; display: flex; align-items: center; justify-content: space-between; padding: 0 0 0 16px; background: var(--color-bg); backdrop-filter: blur(14px); border-bottom: 1px solid var(--border-color); }
.titlebar-left, .titlebar-right, .brand { display: flex; align-items: center; }
.titlebar-drag { flex: 1; height: 100%; }
.titlebar-right { height: 100%; }
.brand-mark { width: 26px; height: 26px; border-radius: 7px; background: var(--color-primary); color: var(--text-on-primary); display: grid; place-items: center; margin-right: 9px; }
.brand-name { font-size: 19px; color: var(--text-strong); font-weight: 700; }
.brand-tag { font-size: 10px; color: var(--color-primary); margin-left: 9px; padding: 2px 6px; border: 1px solid var(--color-indicator); border-radius: 4px; }
.titlebar-right { margin-left: auto; }
.env-chip { display: inline-flex; align-items: center; gap: 6px; font-size: 11px; color: var(--text-muted); padding: 4px 9px; border-radius: 999px; background: var(--surface-panel-2); border: 1px solid var(--border-color); }
.dot-ok { width: 7px; height: 7px; border-radius: 50%; background: var(--color-success); box-shadow: 0 0 0 3px color-mix(in srgb, var(--color-success) 18%, transparent); display: inline-block; }
.dot-bad { background: var(--color-danger); box-shadow: 0 0 0 3px color-mix(in srgb, var(--color-danger) 20%, transparent); }
.env-chip.bad { color: var(--color-danger); border-color: color-mix(in srgb, var(--color-danger) 40%, var(--border-color)); }
@media (max-width: 720px) { .brand-tag, .env-chip { display: none; } }
</style>
