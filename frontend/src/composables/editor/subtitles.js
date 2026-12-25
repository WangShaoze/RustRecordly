export function parseSubtitle(text) {
  const cues = []
  const blocks = text.replace(/\r/g, '').split(/\n\s*\n/)
  for (const block of blocks) {
    const lines = block.split('\n').filter((l) => l.trim())
    if (!lines.length) continue
    let idx = 0
    if (/^\d+$/.test(lines[0].trim()) || lines[0].trim() === 'WEBVTT') idx = 1
    const timeLine = lines[idx]
    if (!timeLine) continue
    const m = timeLine.match(/(\d{1,2}:\d{2}:\d{2}[.,]\d+|\d{1,2}:\d{2}[.,]\d+)\s*-->\s*(\d{1,2}:\d{2}:\d{2}[.,]\d+|\d{1,2}:\d{2}[.,]\d+)/)
    if (!m) continue
    const toSec = (s) => {
      const parts = s.split(':')
      const h = parts.length === 3 ? Number(parts[0]) : 0
      const mi = parts.length === 3 ? Number(parts[1]) : Number(parts[0])
      const rest = parts[parts.length - 1]
      return h * 3600 + mi * 60 + Number(String(rest).replace(',', '.'))
    }
    const body = lines.slice(idx + 1).join('\n').trim()
    if (body) cues.push({ start: toSec(m[1]), end: toSec(m[2]), text: body })
  }
  return cues
}

export function exportSubtitles(fmt, captions) {
  if (!captions.length) return
  const fmtTime = (sec, vtt) => {
    const h = Math.floor(sec / 3600), m = Math.floor((sec % 3600) / 60)
    const s = Math.floor(sec % 60), ms = Math.floor((sec % 1) * 1000)
    return `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}${vtt ? '.' : ','}${String(ms).padStart(3, '0')}`
  }
  const vtt = fmt === 'vtt'
  let out = vtt ? 'WEBVTT\n\n' : ''
  captions.forEach((c, i) => {
    out += `${vtt ? '' : (i + 1) + '\n'}${fmtTime(c.start, vtt)} --> ${fmtTime(c.end, vtt)}\n${c.text}\n\n`
  })
  const blob = new Blob([out], { type: 'text/plain;charset=utf-8' })
  const a = document.createElement('a')
  a.href = URL.createObjectURL(blob)
  a.download = `subtitles.${fmt}`
  a.click()
  URL.revokeObjectURL(a.href)
}
