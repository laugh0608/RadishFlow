import type { Frame, GraphView, Snapshot } from './protocol'
import { sampleDrawing, findObjects, searchText, type DiagramObject } from './diagramObjects.ts'
import { reconcile, type Navigation } from './streamNavigation.ts'
import { phases } from './workbenchStatus.ts'
import { checkLabels } from './preflightProtocol.ts'

export type Tray = 'package' | 'tree' | 'assist' | 'help' | 'preflight'
export type Menu = 'project' | 'status' | 'settings' | 'layers' | 'commands'

export function initialNavigation(frame: Frame, width: number, height: number): Navigation {
  const nav = reconcile(undefined, frame)
  const { graph } = frame.snapshot
  const sample = graph && sampleDrawing(graph)
  if (width < 1120 || height < 680 || !sample) return nav
  return { ...nav, target: { kind: 'device', device: sample.heater.id } }
}

// Creation is the only operation that can add a unit in an authoring session.
// Resolve its real ID from the confirmed graph, never a tag or array index.
export function placedUnit(previous: Frame, current: Frame) {
  const a = previous.snapshot
  const b = current.snapshot
  if (previous.sessionId !== current.sessionId || previous.viewId !== current.viewId ||
      !a.library?.active?.authoring || !b.library?.active?.authoring || a.library.active.caseId !== b.library.active.caseId ||
      !a.controls.layout?.placeId || !b.controls.layout || a.controls.layout.placeId === b.controls.layout.placeId ||
      !a.graph || !b.graph || a.graph.documentId !== b.graph.documentId || a.graph.revision === b.graph.revision ||
      a.graph.units.length + 1 !== b.graph.units.length) return
  const seen = new Set(a.graph.units.map(u => u.id))
  const added = b.graph.units.filter(u => !seen.has(u.id))
  if (added.length === 1) return added[0].id
}

// Only project actions the current snapshot already offers. An accepted result
// remains inspectable during a pause, without implicitly scheduling another run.
export function primaryAction(snapshot: Snapshot) {
  const { controls: c, package: { candidate, bound }, issue, result } = snapshot
  if (c.runId && (c.phase === 'solving' || c.phase === 'verifying')) return 'cancel'
  if (c.phase !== 'idle') return 'busy'
  if (c.pendingDrafts) return 'draft'
  if (snapshot.library?.active?.authoring) {
    if (!c.basis) return 'authoring'
    if (candidate || !bound) return 'check'
    if (c.basis.reviews.length) return 'review'
    if (c.preflight?.status !== 'ready') return 'preflight'
    if (c.canResume && !result) return 'resume'
  }
  if (issue && issue.code !== 'studio.pr76.basis_required') return 'problem'
  if (!bound || candidate || issue) return 'check'
  if (result) return 'result'
  return c.canResume ? 'resume' : 'wait'
}

export function phaseLabel(snapshot: Snapshot) {
  const { controls: c, result } = snapshot
  if (c.phase === 'draining' && c.mode === 'paused') return '正在取消'
  if (c.phase !== 'idle') return phases[c.phase]
  if (c.basis?.reviews.length && snapshot.package.bound) return '待复核'
  if (c.reviewingSaved) return '查阅中'
  if (c.pendingDrafts) return c.pendingDrafts + ' 项草稿'
  if (snapshot.library?.active?.authoring) {
    if (!c.preflight) return '待补全'
    if (c.preflight.status !== 'ready') return checkLabels[c.preflight.status]
    if (snapshot.issue) return '有问题'
  }
  if (primaryAction(snapshot) === 'problem') return '有问题'
  if (primaryAction(snapshot) === 'check') return '待确认'
  return c.mode === 'paused' ? '已暂停' : result ? '已收敛' : '自动计算'
}

export const shortcuts = [
  { label: '流股表', key: 'R', action: 'table' },
  { label: '工程浏览器', key: 'B', action: 'tree' },
  { label: '物性包与合成组分', key: 'PR76', action: 'package' },
  { label: '使用帮助', key: '?', action: 'help' },
] as const

export function suggestions(query: string) {
  const value = query.trim().toLowerCase()
  return shortcuts.filter(x => x.label.includes(value) || x.key.toLowerCase() === value)
}

export type Choice = DiagramObject | typeof shortcuts[number]

export function commandChoices(graph: GraphView | null, query: string, hidePackage = false) {
  const text = searchText(query)
  const commands = suggestions(text).filter(item => !hidePackage || item.action !== 'package')
  if (!text) return { items: commands, match: undefined, filter: undefined }
  const objects = findObjects(graph, query)
  // R and B are existing shortcuts, even when English names contain those letters.
  // Resolve ambiguity before capping the popup, including matches below the fold.
  const match = commands.length === 1 ? commands[0] : objects.exact
  const items: Choice[] = [...commands, ...objects.items].slice(0, 6)
  return { items, match, filter: !match && objects.items.length ? text : undefined }
}
