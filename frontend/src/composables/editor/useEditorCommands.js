import { onMounted, onUnmounted } from 'vue'
import { saveCurrentTimeline } from '../../stores/project.js'
import {
  selectedClipId, selectedMediaClipId, removeClip, removeMediaClip,
  undo, redo, toggleMute, toggleMediaMute, splitClipAt, splitMediaClipAt,
  moveClip, duplicateClip, duplicateMediaClip,
} from '../../stores/editor.js'
import { selectedOverlayId, removeOverlay } from '../../stores/overlays.js'

export function useEditorCommands({ activeTimelineClip, currentTime, seekToTime, togglePlay }) {
  function doSplit() {
    if (selectedMediaClipId.value) splitMediaClipAt(selectedMediaClipId.value, currentTime.value)
    else {
      const info = activeTimelineClip.value
      if (info) splitClipAt(info.clip.id, currentTime.value)
    }
  }
  function doUndo() { undo() }
  function doRedo() { redo() }
  function doDelete() {
    if (selectedOverlayId.value) removeOverlay(selectedOverlayId.value)
    else if (selectedMediaClipId.value) removeMediaClip(selectedMediaClipId.value)
    else if (selectedClipId.value) removeClip(selectedClipId.value)
  }
  function doDuplicate() {
    if (selectedMediaClipId.value) duplicateMediaClip(selectedMediaClipId.value)
    else if (selectedClipId.value) duplicateClip(selectedClipId.value)
  }
  function doMove(dir) { if (selectedClipId.value) moveClip(selectedClipId.value, dir) }
  function doMute() {
    if (selectedMediaClipId.value) toggleMediaMute(selectedMediaClipId.value)
    else if (selectedClipId.value) toggleMute(selectedClipId.value)
  }

  function onGlobalKey(e) {
    if (e.target && /^(INPUT|TEXTAREA|SELECT)$/.test(e.target.tagName)) return
    const mod = e.ctrlKey || e.metaKey
    const k = e.key.toLowerCase()
    if (mod && k === 'z') { e.preventDefault(); e.shiftKey ? doRedo() : doUndo(); return }
    if (mod && k === 'y') { e.preventDefault(); doRedo(); return }
    if (mod && k === 's') { e.preventDefault(); saveCurrentTimeline(); return }
    if (e.code === 'Space') { e.preventDefault(); togglePlay(); return }
    if (e.key === 'Delete' || e.key === 'Backspace') { e.preventDefault(); doDelete(); return }
    if (k === 's') { e.preventDefault(); doSplit(); return }
    if (k === 'd' && mod) { e.preventDefault(); doDuplicate(); return }
    if (e.key === 'ArrowLeft') { e.preventDefault(); seekToTime(currentTime.value - 1); return }
    if (e.key === 'ArrowRight') { e.preventDefault(); seekToTime(currentTime.value + 1); return }
  }
  onMounted(() => window.addEventListener('keydown', onGlobalKey))
  onUnmounted(() => window.removeEventListener('keydown', onGlobalKey))

  return { doSplit, doUndo, doRedo, doDelete, doDuplicate, doMove, doMute }
}
