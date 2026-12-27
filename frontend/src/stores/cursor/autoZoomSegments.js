import { telemetryMap } from './telemetry.js'
import { outputDuration } from './motion.js'

const PRE = 0.35
const POST = 1.8
const MIN_LEN = 2.0

function toTimelineClick(click, clip, offset) {
  const speed = clip.speed || 1
  return {
    t: offset + (click.t - clip.trimStart) / speed,
    x: Math.max(0, Math.min(1, click.x)),
    y: Math.max(0, Math.min(1, click.y)),
  }
}

function collectTimelineClicks(clips) {
  const clicks = []
  let offset = 0
  for (const clip of clips) {
    const meta = telemetryMap[clip.path]
    const clipClicks = meta?.clicks?.length ? meta.clicks : []
    for (const click of clipClicks) {
      if (click.t < clip.trimStart || click.t > clip.trimEnd) continue
      clicks.push(toTimelineClick(click, clip, offset))
    }
    offset += outputDuration(clip)
  }
  return clicks
}

function shouldJoinCluster(click, cluster) {
  const previous = cluster.items[cluster.items.length - 1]
  const meanX = cluster.sx / cluster.items.length
  const meanY = cluster.sy / cluster.items.length
  const distanceToMean = Math.hypot(click.x - meanX, click.y - meanY)
  const distanceToPrevious = Math.hypot(click.x - previous.x, click.y - previous.y)
  return click.t - previous.t <= 1.6 && (distanceToMean <= 0.32 || distanceToPrevious <= 0.18)
}

function clusterClicks(clicks) {
  const clusters = []
  for (const click of clicks) {
    const current = clusters[clusters.length - 1]
    if (current && shouldJoinCluster(click, current)) {
      current.items.push(click)
      current.sx += click.x
      current.sy += click.y
      continue
    }
    clusters.push({ items: [click], sx: click.x, sy: click.y })
  }
  return clusters
}

function createZoomCandidate(cluster, totalDuration, amount) {
  const firstTime = cluster.items[0].t
  const lastTime = cluster.items[cluster.items.length - 1].t
  let start = Math.max(0, firstTime - PRE)
  let end = Math.min(totalDuration, Math.max(lastTime + POST, start + MIN_LEN))
  if (end - start < MIN_LEN) start = Math.max(0, end - MIN_LEN)
  const lo = 0.5 / amount
  const hi = Math.max(lo, 1 - 0.5 / amount)
  return {
    start,
    end,
    focusX: Math.max(lo, Math.min(hi, cluster.sx / cluster.items.length)),
    focusY: Math.max(lo, Math.min(hi, cluster.sy / cluster.items.length)),
    amount,
  }
}

function shouldMerge(previous, segment) {
  if (!previous || segment.start >= previous.end + 0.4) return false
  const distance = Math.hypot(segment.focusX - previous.focusX, segment.focusY - previous.focusY)
  return segment.start < previous.end || distance < 0.22
}

function mergeIntoPrevious(previous, segment, totalDuration) {
  previous.end = Math.min(totalDuration, Math.max(previous.end, segment.end))
  const weight = previous.weight + 1
  previous.focusX = (previous.focusX * previous.weight + segment.focusX) / weight
  previous.focusY = (previous.focusY * previous.weight + segment.focusY) / weight
  previous.weight = weight
}

function mergeZoomCandidates(candidates, totalDuration) {
  const merged = []
  for (const segment of candidates) {
    const previous = merged[merged.length - 1]
    if (shouldMerge(previous, segment)) {
      mergeIntoPrevious(previous, segment, totalDuration)
      continue
    }
    merged.push({ ...segment, weight: 1 })
  }
  for (const zoom of merged) delete zoom.weight
  return merged
}

export function buildAutoZoomSegments(clips, amount, totalDuration) {
  const clicks = collectTimelineClicks(clips)
  if (!clicks.length) return []
  clicks.sort((a, b) => a.t - b.t)
  const candidates = clusterClicks(clicks).map((cluster) => (
    createZoomCandidate(cluster, totalDuration, amount)
  ))
  return mergeZoomCandidates(candidates, totalDuration)
}
