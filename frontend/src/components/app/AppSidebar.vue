<script setup>
import { ref, computed } from 'vue'
import AppIcon from '../AppIcon.vue'
import { theme, themeOptions as themes } from '../../stores/theme.js'

const props = defineProps({
  currentView: { type: String, required: true },
  collapsed: { type: Boolean, required: true },
})
const emit = defineEmits(['navigate', 'toggle'])
const themeMenuOpen = ref(false)
const navItems = [
  { id: 'home', label: '首页', icon: 'home' },
  { id: 'record', label: '录制', icon: 'record' },
  { id: 'library', label: '素材库', icon: 'layers' },
  { id: 'settings', label: '设置', icon: 'settings' },
]
const currentThemeLabel = computed(
  () => themes.find((t) => t.id === theme.value)?.name || '浅色 · 规范',
)
</script>

<template>
  <nav class="sidebar" :class="{ collapsed: props.collapsed }">
    <button
      class="collapse-btn"
      :title="props.collapsed ? '展开导航栏 (Ctrl+B)' : '收起导航栏 (Ctrl+B)'"
      :aria-label="props.collapsed ? '展开导航栏' : '收起导航栏'"
      :aria-expanded="!props.collapsed"
      @click="emit('toggle')"
    >
      <AppIcon :name="props.collapsed ? 'chevronRight' : 'chevronDown'" :size="15" />
    </button>

    <div class="nav-list">
      <button
        v-for="item in navItems"
        :key="item.id"
        class="nav-item"
        :class="{ active: props.currentView === item.id }"
        :aria-label="item.label"
        @click="emit('navigate', item.id)"
      >
        <span class="nav-icon"><AppIcon :name="item.icon" :size="21" /></span>
        <span class="nav-text">
          <span class="nav-label">{{ item.label }}</span>
        </span>
        <span v-if="props.currentView === item.id" class="nav-indicator"></span>
        <span v-if="props.collapsed" class="nav-tip">{{ item.label }}</span>
      </button>
    </div>

    <div class="sidebar-bottom">
      <div class="theme-switcher">
        <button
          class="theme-current"
          :title="props.collapsed ? currentThemeLabel : ''"
          @click="themeMenuOpen = !themeMenuOpen"
        >
          <AppIcon :name="themes.find((t) => t.id === theme)?.icon || 'sun'" :size="17" />
          <span class="theme-current-label">{{ currentThemeLabel }}</span>
          <AppIcon name="chevronDown" :size="14" class="chev" :class="{ open: themeMenuOpen }" />
        </button>
        <transition name="pop">
          <div v-if="themeMenuOpen" class="theme-menu card">
            <div class="theme-menu-title section-title">外观主题</div>
            <button
              v-for="t in themes"
              :key="t.id"
              class="theme-option"
              :class="{ selected: theme === t.id }"
              @click="theme = t.id; themeMenuOpen = false"
            >
              <span class="theme-option-icon"><AppIcon :name="t.icon" :size="16" /></span>
              <span class="theme-option-text">
                <span class="theme-option-name">{{ t.name }}</span>
                <span class="theme-option-desc">{{ t.desc }}</span>
              </span>
              <span v-if="theme === t.id" class="theme-check"><AppIcon name="check" :size="14" /></span>
            </button>
          </div>
        </transition>
      </div>
      <div class="sidebar-status font-data">
        <span class="dot-ok"></span> LOCAL MODE
      </div>
    </div>
  </nav>
</template>

<style scoped>
.sidebar { --sb-width: clamp(148px, 12vw, 190px); --sb-pad-x: 10px; --sb-align: flex-start; --sb-pad-y: 11px 12px; --label-display: flex; --menu-width: 100%; --menu-left: 0; --menu-right: auto; --menu-bottom: calc(100% + 8px); --indicator-left: -10px; width: var(--sb-width); flex: 0 0 var(--sb-width); background: var(--color-bg); backdrop-filter: blur(14px); border-right: 1px solid var(--border-color); display: flex; flex-direction: column; padding: clamp(10px, 1vh, 16px) var(--sb-pad-x); position: relative; z-index: 30; transition: background var(--transition), width var(--transition), flex-basis var(--transition); }
.sidebar.collapsed { --sb-width: 58px; --sb-pad-x: 7px; --sb-align: center; --sb-pad-y: 11px 0; --label-display: none; --menu-width: 190px; --menu-left: calc(100% + 12px); --menu-right: auto; --menu-bottom: -4px; --indicator-left: -7px; }
.nav-list { display: flex; flex-direction: column; gap: 5px; }
.nav-item { position: relative; display: flex; align-items: center; justify-content: var(--sb-align); gap: 12px; width: 100%; padding: var(--sb-pad-y); border-radius: var(--radius-md); color: var(--text-muted); text-align: left; transition: all var(--transition); }
.nav-item:hover { background: var(--surface-hover); color: var(--text-base); }
.nav-item.active { background: var(--surface-active); color: var(--color-selected); }
.nav-icon { display: grid; place-items: center; width: 22px; }
.nav-text { display: var(--label-display); flex-direction: column; line-height: 1.2; }
.nav-label { font-size: 14px; font-weight: 600; }
.nav-indicator { position: absolute; left: var(--indicator-left); top: 50%; transform: translateY(-50%); width: 3px; height: 22px; border-radius: 0 3px 3px 0; background: var(--color-selected); }
.nav-tip { position: absolute; left: calc(100% + 12px); top: 50%; transform: translateY(-50%) translateX(-4px); padding: 5px 10px; border-radius: var(--radius-sm); background: var(--surface-inset); border: 1px solid var(--border-strong); color: var(--text-strong); font-size: 11px; font-weight: 600; white-space: nowrap; opacity: 0; pointer-events: none; z-index: 30; box-shadow: var(--shadow-panel); transition: opacity 120ms ease, transform 120ms ease; }
.nav-item:hover .nav-tip { opacity: 1; transform: translateY(-50%) translateX(0); }
.collapse-btn { position: absolute; top: 50%; right: -11px; transform: translateY(-50%); width: 22px; height: 34px; border-radius: 6px; display: grid; place-items: center; background: var(--surface-panel); border: 1px solid var(--border-color); color: var(--text-muted); z-index: 20; transition: all var(--transition); box-shadow: var(--shadow-panel); }
.collapse-btn:hover { color: var(--color-selected); border-color: var(--color-indicator); background: var(--surface-panel-2); }
.collapse-btn svg { transition: transform var(--transition); }
.sidebar:not(.collapsed) .collapse-btn svg { transform: rotate(-90deg); }
.sidebar.collapsed .collapse-btn svg { transform: rotate(90deg); }
.sidebar-bottom { margin-top: auto; }
.theme-switcher { position: relative; }
.theme-current { width: 100%; display: flex; align-items: center; justify-content: var(--sb-align); gap: 8px; padding: 9px var(--sb-pad-x); border-radius: var(--radius-md); background: var(--surface-panel-2); border: 1px solid var(--border-color); color: var(--text-base); font-size: 12px; }
.theme-current:hover { border-color: var(--color-indicator); }
.theme-current-label { flex: 1; text-align: left; display: var(--label-display); }
.chev { transition: transform var(--transition); display: var(--label-display); }
.chev.open { transform: rotate(180deg); }
.theme-menu { position: absolute; bottom: var(--menu-bottom); left: var(--menu-left); right: var(--menu-right); width: var(--menu-width); padding: 8px; z-index: 40; }
.theme-menu-title { font-size: 13px; padding: 4px 6px 8px; display: var(--label-display); }
.theme-option { display: flex; align-items: center; gap: 9px; width: 100%; padding: 7px 6px; border-radius: var(--radius-sm); text-align: left; transition: background var(--transition); }
.theme-option:hover { background: var(--surface-hover); }
.theme-option.selected { background: var(--surface-active); }
.theme-option-icon { color: var(--color-primary); display: grid; place-items: center; }
.theme-option-text { display: flex; flex-direction: column; flex: 1; }
.theme-option-name { font-size: 12px; color: var(--text-strong); font-weight: 600; }
.theme-option-desc { font-size: 10px; color: var(--text-muted); }
.theme-check { color: var(--color-selected); display: grid; place-items: center; }
.sidebar-status { display: var(--label-display); align-items: center; gap: 6px; font-size: 9px; color: var(--text-muted); margin-top: 12px; padding: 0 4px; }
.dot-ok { width: 7px; height: 7px; border-radius: 50%; background: var(--color-success); box-shadow: 0 0 0 3px color-mix(in srgb, var(--color-success) 18%, transparent); display: inline-block; }
.pop-enter-active, .pop-leave-active { transition: all 160ms ease; }
.pop-enter-from, .pop-leave-to { opacity: 0; transform: translateY(8px); }
@media (max-width: 1080px) {
  .sidebar { --sb-width: 58px; --sb-pad-x: 7px; --sb-align: center; --sb-pad-y: 11px 0; --label-display: none; --menu-width: 190px; --menu-left: calc(100% + 12px); --menu-right: auto; --menu-bottom: -4px; --indicator-left: -7px; }
  .collapse-btn { display: none; }
}
</style>
