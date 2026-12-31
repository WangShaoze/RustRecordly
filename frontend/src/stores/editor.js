import {
  undo as undoTimeline,
  redo as redoTimeline,
  serializeMediaTimeline as serializeMediaTimelineState,
  restoreMediaTimeline as restoreMediaTimelineState,
  restoreTimeline as restoreTimelineState,
} from './editor/timeline.js'
import {
  linkedMediaFor, syncLinkedMedia, fillClipMeta, fillMediaMeta,
} from './editor/media.js'

/**
 * 编辑器公共 store：时间轴状态、编辑命令、历史栈和真实导出。
 *
 * - clips 数组顺序即时间轴顺序，与后端 export_video 的 concat 顺序一致
 * - trimStart/trimEnd 是「源素材」区间（秒），speed 只影响输出时长
 * - 每次编辑走 commit()：先压历史快照，再执行，预览/导出共享同一份 clips
 */

export {
  clips, selectedClipId, timelineDirty,
  mediaTracks, mediaClips, selectedMediaClipId, selectedTrackId,
  selectedClip, selectedMediaClip,
  outputDuration, totalDuration, totalDurationLabel, mediaClipStart,
  canUndo, canRedo, resetClips, serializeTimeline,
  cameraShadowStrength, cameraSoftBlur,
} from './editor/timeline.js'

export {
  removeMediaClip, selectTrack, addMediaTrack, removeMediaTrack,
  toggleMediaTrackFlag, splitMediaClipAt, duplicateMediaClip,
  toggleMediaMute, updateMediaClip,
} from './editor/media.js'

export {
  addAssetClip, addAssetToTimeline, removeClip,
  trimClip, beginTrim, applyTrim, endTrim,
  changeSpeed, changeVolume, toggleMute,
  splitClipAt, moveClip, duplicateClip,
} from './editor/clips.js'

export {
  exportState, exportProgress, exportedPath, startExport, cancelExport,
} from './editor/export.js'

// 组合根显式提供媒体能力，避免时间轴模块反向依赖媒体模块。
const timelineMediaOperations = {
  linkedMediaFor,
  syncLinkedMedia,
  fillClipMeta,
  fillMediaMeta,
}

export function undo() {
  return undoTimeline(syncLinkedMedia)
}

export function redo() {
  return redoTimeline(syncLinkedMedia)
}

export function serializeMediaTimeline() {
  return serializeMediaTimelineState(syncLinkedMedia)
}

export function restoreMediaTimeline(data) {
  return restoreMediaTimelineState(data, syncLinkedMedia)
}

export function restoreTimeline(items, media = null) {
  return restoreTimelineState(items, media, timelineMediaOperations)
}
