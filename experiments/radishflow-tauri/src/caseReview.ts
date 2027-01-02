import type { CaseEntry, LibraryView } from './protocol'

export function nameIssue(input: string, entries: CaseEntry[]) {
  const name = input.trim()
  if (!name) return '请输入案例名称。'
  if (Array.from(name).length > 60) return '名称最多 60 个字符。'
  if (/[\p{Cc}\\/]/u.test(name)) return '名称不能包含斜线、反斜线或控制字符。'
  if (entries.some(entry => entry.name.toLowerCase() === name.toLowerCase())) return '案例名称已存在，请换一个名称。'
}

export function forkName(source: string, entries: CaseEntry[]) {
  const names = new Set(entries.map(entry => entry.name.toLowerCase()))
  const characters = Array.from(source.trim())
  for (let n = 1; ; n++) {
    const suffix = n === 1 ? '_Copy' : '_Copy_' + n
    const name = characters.slice(0, 60 - suffix.length).join('') + suffix
    if (!names.has(name.toLowerCase())) return name
  }
}

export function reviewedCase(library: LibraryView, source: { caseId: string, previewId: string }) {
  if (!library.loaded || library.active) return
  return library.entries.find(entry => entry.caseId === source.caseId &&
    entry.previewId === source.previewId && openable(entry))
}

export function reviewedVersionSource(library: LibraryView, source: { caseId: string, previewId: string }) {
  const entry = reviewedCase(library, source)
  return entry?.authoring === false ? entry : undefined
}

export function recentCases(entries: CaseEntry[]) {
  return [...entries].sort((a, b) => (b.savedAtMs ?? -1) - (a.savedAtMs ?? -1))
}

export function openable(entry: CaseEntry) {
  return !!entry.previewId && entry.checks.length > 0 && !entry.checks.some(row => row.status === 'blocked')
}

export function overview(entry: CaseEntry) {
  if (!openable(entry)) return '无法打开'
  if (!entry.softwareVersion || !entry.lastSavedWithVersion || entry.checks.some(row => row.status !== 'ok')) {
    return '请核对'
  }
  return '可打开'
}

export function baseline(entry: CaseEntry) {
  const base = 'V' + (entry.baseVersion ?? 0)
  return (entry.differsFromBase ?? entry.differsFromV0) ? '基于 ' + base + ' · 有改动' : '与 ' + base + ' 相同'
}

const dateTime = new Intl.DateTimeFormat('zh-CN', {
  year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', hourCycle: 'h23',
})

export function savedAt(ms: number | null) {
  return ms === null || !Number.isFinite(new Date(ms).valueOf()) ? '未知' : dateTime.format(ms)
}
