<script setup>
import { computed } from 'vue'
import HomeView from './views/HomeView.vue'
import RecordView from './views/RecordView.vue'
import EditorView from './views/EditorView.vue'
import LibraryView from './views/LibraryView.vue'
import OpenView from './views/OpenView.vue'
import SettingsView from './views/SettingsView.vue'
import AppTitleBar from './components/app/AppTitleBar.vue'
import AppSidebar from './components/app/AppSidebar.vue'
import AppGlobalFeedback from './components/app/AppGlobalFeedback.vue'
import AppCloseDialog from './components/app/AppCloseDialog.vue'
import { useAppNavigation } from './composables/useAppNavigation.js'
import { useRecorderIntegration } from './composables/useRecorderIntegration.js'

const {
  currentView, currentSub, sidebarCollapsed, toggleSidebar, onNavigate, onNavigateSub,
} = useAppNavigation()
const {
  closeDialog, ffmpegStatus, keepInTray, exitApplication,
} = useRecorderIntegration(currentView)

const viewComponents = {
  home: HomeView,
  record: RecordView,
  editor: EditorView,
  library: LibraryView,
  open: OpenView,
  settings: SettingsView,
}
const activeComponent = computed(() => viewComponents[currentView.value])
</script>

<template>
  <div class="app-shell" :class="{ fullscreen: currentView === 'editor' }">
    <AppTitleBar v-if="currentView !== 'editor'" :ffmpeg-status="ffmpegStatus" />

    <div class="body-row">
      <AppSidebar
        v-if="currentView !== 'editor'"
        :current-view="currentView"
        :collapsed="sidebarCollapsed"
        @navigate="currentView = $event"
        @toggle="toggleSidebar"
      />
      <main class="content">
        <component
          :is="activeComponent"
          :tab="currentSub"
          @navigate="onNavigate"
          @navigate-sub="onNavigateSub"
          @openLibrary="onNavigate('library')"
          @back="onNavigate('home')"
        />
      </main>
    </div>

    <AppGlobalFeedback @navigate="onNavigate" />
    <AppCloseDialog
      v-model="closeDialog"
      @keep-in-tray="keepInTray"
      @exit="exitApplication"
    />
  </div>
</template>

<style scoped>
.app-shell { height: 100%; display: flex; flex-direction: column; background: var(--surface-app); }
.body-row { flex: 1; display: flex; min-height: 0; }
.content { flex: 1; min-width: 0; overflow: hidden; display: flex; }
.app-shell.fullscreen .editor { animation: editorIn 220ms ease; }
@keyframes editorIn { from { opacity: 0; } to { opacity: 1; } }

.tray-placeholder { flex: 1; display: grid; place-items: center; padding: 24px; background: radial-gradient(circle at 50% 30%, color-mix(in srgb, var(--color-primary) 9%, transparent), transparent 55%), var(--surface-app); }
.tray-card { max-width: 460px; padding: 30px 32px; display: flex; flex-direction: column; align-items: center; text-align: center; gap: 10px; }
.tray-icon { width: 54px; height: 54px; border-radius: 14px; display: grid; place-items: center; background: color-mix(in srgb, var(--color-primary) 13%, transparent); color: var(--color-primary); margin-bottom: 4px; }
.tray-card .section-title { font-size: 20px; }
.tray-sub { font-size: 12px; color: var(--text-muted); line-height: 1.75; }
.tray-time { font-size: 32px; color: var(--color-badge); font-weight: 700; letter-spacing: 1px; margin: 4px 0; }
.tray-actions { display: flex; gap: 9px; margin-top: 8px; flex-wrap: wrap; justify-content: center; }
.tray-hint { font-size: 10px; color: var(--text-muted); margin-top: 10px; padding-top: 12px; border-top: 1px solid var(--border-color); width: 100%; }
.tray-hint kbd { display: inline-block; padding: 1px 5px; border-radius: 4px; background: var(--surface-panel-2); border: 1px solid var(--border-color); font-size: 9px; color: var(--text-base); }
</style>
