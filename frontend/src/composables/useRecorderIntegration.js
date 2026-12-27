import { ref, onMounted, onBeforeUnmount } from 'vue'
import { targetCollectionId } from '../stores/tray.js'
import { refreshAssets, builtinCollectionId } from '../stores/assets.js'
import { invoke } from '../api'
import { hideMainWindow } from './recorder/mainWindow.js'
import {
  createRecorderBarIntegration, mountRecorderBar, unmountRecorderBar,
} from './recorder/recorderBarIntegration.js'

export function useRecorderIntegration(currentView) {
  const closeDialog = ref(false)
  const ffmpegStatus = ref(null)
  const recorderBar = createRecorderBarIntegration({ currentView, closeDialog })

  async function refreshFfmpegStatus() {
    const status = await invoke('ffmpeg_status').catch(() => null)
    ffmpegStatus.value = status
    return status
  }

  async function keepInTray() {
    closeDialog.value = false
    await hideMainWindow()
  }

  async function exitApplication() {
    closeDialog.value = false
    try { await invoke('exit_app') } catch (error) { console.warn(error) }
  }

  onMounted(async () => {
    window.addEventListener('keydown', recorderBar.onGlobalKeydown)
    refreshAssets()
    await refreshFfmpegStatus()
    if (!targetCollectionId.value) targetCollectionId.value = builtinCollectionId()
    await mountRecorderBar(recorderBar)
  })

  onBeforeUnmount(() => {
    window.removeEventListener('keydown', recorderBar.onGlobalKeydown)
    unmountRecorderBar(recorderBar)
  })

  return { closeDialog, ffmpegStatus, keepInTray, exitApplication }
}
