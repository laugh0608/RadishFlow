import type { Frame, Snapshot } from './protocol'
import { sampleDrawing, diagramObjects, sameObject, type ObjectRef } from './diagramObjects.ts'
import { variableRows } from './variableBrowser.ts'
import { comparisonOptions, type Pair } from './streamComparison.ts'
import { streamColumns } from './streamGrid.ts'
import type { CheckIssue } from './preflightProtocol.ts'

export type TableMode = 'bottom' | 'expanded'
export type TableTab = 'values' | 'composition'
export type Position = { left: number, top: number, pageTop: number, column?: string }
type Target =
  | { kind: 'found', object: ObjectRef }
  | { kind: 'device', device: string }
  | { kind: 'stream', id: string, details: boolean, column?: string, origin?: Position & { mode: TableMode, tab: TableTab, pair?: Pair } }

export type Navigation = {
  scope: string
  resultId: string | undefined
  target?: Target
  pair?: Pair
  mode?: TableMode
  tab: TableTab
  notice?: string
  focus?: { at: 'diagram' | 'pick' | 'card' | 'unit' | 'opener' | 'editor', check?: CheckIssue }
    | { at: 'variable', field: string, balance: boolean }
    | { at: 'compare', id?: string, restore?: Position }
    | { at: 'table', restore?: Position }
}

export type Action =
  | { type: 'variable', scope: string, key: string }
  | { type: 'pick', object: ObjectRef, hidden?: boolean }
  | { type: 'find', object: ObjectRef, scope: string }
  | { type: 'device', device: string | null, check?: CheckIssue }
  | { type: 'table', mode?: TableMode }
  | { type: 'tab', tab: TableTab }
  | { type: 'cell', id: string, column?: string }
  | { type: 'diagram' | 'details', id: string }
  | { type: 'compare', pair: Pair, previous?: Pair }
  | { type: 'locate', id: string, position: Position, pair?: Pair }
  | { type: 'return' }

export function reading(snapshot: Snapshot, id: string) {
  if (!snapshot.graph?.streams.some(s => s.id === id)) return
  return snapshot.result?.readings.streams.find(r => r.id === id)
}

function onDrawing(snapshot: Snapshot, object: ObjectRef) {
  return diagramObjects(snapshot.graph).some(o => sameObject(object, o))
}

export function cardOpen({ target, mode }: Navigation) {
  return !mode && (target?.kind === 'device' || (target?.kind === 'stream' && target.details))
}

// The revision can stay fixed across duty edits. A result token is local to a
// session and view, and even a matching token cannot restore a deleted object.
export function reconcile(nav: Navigation | undefined, frame: Frame): Navigation {
  const { graph, result } = frame.snapshot
  const scope = JSON.stringify([frame.sessionId, frame.viewId, graph?.documentId])
  const resultId = result?.resultId
  if (nav?.scope !== scope) {
    return { scope, resultId, tab: 'values',
      notice: nav?.target || nav?.pair
        ? '会话已切换，原选择已清除。' : undefined }
  }
  const current = nav.target
  const pair = nav.pair ?? (current?.kind === 'stream' ? current.origin?.pair : undefined)
  if (pair && comparisonOptions(frame.snapshot, scope).pair(pair.reference, pair.other)?.key !== pair.key) {
    return { scope, resultId, tab: nav.tab, mode: nav.mode, focus: nav.mode ? { at: 'table' } : undefined,
      notice: '原结果或物料连接已变化，已清除双股对照。' }
  }
  if ((current?.kind === 'found' && !onDrawing(frame.snapshot, current.object)) ||
      (current?.kind === 'device' && !graph?.units.some(u => u.id === current.device))) {
    return { scope, resultId, tab: nav.tab, mode: nav.mode, notice: '原对象或连接已改变，已清除选择。' }
  }
  if (nav.target?.kind === 'stream' &&
      (resultId !== nav.resultId || !reading(frame.snapshot, nav.target.id))) {
    return { scope, resultId, tab: nav.tab, mode: nav.mode,
      notice: nav.target.origin ? '无法返回原表 · 原计算结果已失效。' : '原流股选择已失效。' }
  }
  if (nav.target?.kind === 'stream') {
    const { origin, column } = nav.target
    const key = origin?.column ?? column
    if (key && !streamColumns(origin?.tab ?? nav.tab, graph?.components ?? []).some(c => c.key === key)) {
      return { ...nav, target: { ...nav.target, origin: undefined, column: undefined },
        focus: undefined, notice: '原列已不在表中，已清除单元格位置。' }
    }
  }
  return resultId === nav.resultId ? nav : { ...nav, resultId }
}

export function navigate(previous: Navigation, frame: Frame, action: Action): Navigation {
  const nav = reconcile(previous, frame)
  if (nav !== previous) return nav
  const { target, mode } = nav
  const base = { ...nav, pair: undefined, notice: undefined, focus: undefined }
  switch (action.type) {
    case 'variable': {
      if (action.scope !== nav.scope) return nav
      const row = variableRows(frame.snapshot).find(item => item.key === action.key)
      if (!row) return nav
      const { object, field, source } = row
      if (object.kind === 'stream') {
        if (!reading(frame.snapshot, object.id)) return nav
        return { ...base, mode: 'bottom', tab: field.startsWith('component:') ? 'composition' : 'values',
          target: { kind: 'stream', id: object.id, details: false, column: field }, focus: { at: 'table' } }
      }
      const balance = source === '能量收支'
      if (balance && row.value == null) return nav
      return { ...base, mode: undefined, target: { kind: 'device', device: object.id },
        focus: { at: 'variable', field, balance } }
    }
    case 'pick': {
      // The first click must leave the camera and panel footprint untouched.
      const { kind, id } = action.object
      if (!onDrawing(frame.snapshot, action.object)) return nav
      const follow = cardOpen(nav) && !action.hidden
      const focus = { at: 'pick' } as const
      if (kind === 'unit') {
        return { ...base, focus, target: follow
          ? { kind: 'device', device: id } : { kind: 'found', object: { kind, id } } }
      }
      if (!reading(frame.snapshot, id)) {
        if (!frame.snapshot.graph || sampleDrawing(frame.snapshot.graph)) return nav
        return { ...base, focus, target: { kind: 'found', object: action.object } }
      }
      const origin = target?.kind === 'stream' && target.id === id ? target.origin : undefined
      return { ...base, focus, target: { kind, id, details: follow, origin } }
    }
    case 'find': {
      // This is a drawing selection only. Never inherit a result or table return.
      if (action.scope !== nav.scope || !onDrawing(frame.snapshot, action.object)) return nav
      const { kind, id, attachment } = action.object
      return { ...base, mode: undefined, target: { kind: 'found', object: { kind, id, attachment } },
        focus: { at: 'diagram' } }
    }
    case 'device': {
      if (action.device === null) return { ...base, target: undefined, mode: undefined }
      if (!frame.snapshot.graph?.units.some(u => u.id === action.device)) return nav
      const draft = frame.snapshot.drafts.find(d => d.unitId === action.device)
      return { ...base, target: { kind: 'device', device: action.device }, mode: undefined,
        focus: action.check && draft?.canEdit ? { at: 'editor', check: action.check } :
          { at: draft?.canEdit ? 'editor' : 'unit' } }
    }
    case 'compare': {
      if (!mode || nav.pair !== action.previous) return nav
      const { reference, other, key } = action.pair
      const pair = comparisonOptions(frame.snapshot, nav.scope).pair(reference, other)
      if (!pair || pair.key !== key) return nav
      return { ...base, pair, target: undefined, mode: nav.pair ? mode : 'expanded',
        focus: nav.pair ? undefined : { at: 'compare' } }
    }
    case 'tab':
      return { ...base, tab: action.tab, target: target?.kind === 'stream' && action.tab !== nav.tab
        ? { ...target, column: undefined } : target }
    case 'table': {
      if (action.mode && nav.pair) return { ...base, pair: nav.pair, mode: action.mode, focus: { at: 'compare' } }
      // A search locates a drawing object. Only opening its current result
      // makes it a table selection, without borrowing any earlier return.
      let row = target
      if (target?.kind === 'stream') row = { ...target, origin: undefined }
      else if (action.mode && target?.kind === 'found' && target.object.kind === 'stream' &&
          reading(frame.snapshot, target.object.id)) {
        row = { kind: 'stream', id: target.object.id, details: false }
      }
      return { ...base, mode: action.mode, target: row,
        focus: action.mode ? { at: 'table' } : { at: 'opener' } }
    }
    case 'return':
      if (target?.kind !== 'stream' || !target.origin) return nav
      if (target.origin.pair) {
        return { ...base, mode: target.origin.mode, pair: target.origin.pair, tab: target.origin.tab,
          target: undefined, focus: { at: 'compare', id: target.id, restore: target.origin } }
      }
      return { ...base, mode: target.origin.mode, tab: target.origin.tab,
        target: { kind: 'stream', id: target.id, details: false, column: target.origin.column },
        focus: { at: 'table', restore: target.origin } }
  }
  if (!reading(frame.snapshot, action.id)) return nav
  const same = target?.kind === 'stream' && target.id === action.id
  const stream = { kind: 'stream' as const, id: action.id, details: false }
  switch (action.type) {
    case 'locate':
      if (!mode || nav.pair !== action.pair ||
          (nav.pair && action.id !== nav.pair.reference && action.id !== nav.pair.other)) return nav
      return { ...base, mode: undefined, focus: { at: 'diagram' },
        target: { ...stream, origin: { ...action.position, mode, tab: nav.tab, ...(nav.pair && { pair: nav.pair }) } } }
    case 'cell':
      return mode && !nav.pair ? { ...base, target: { ...stream, column: action.column } } : nav
    case 'details':
      return { ...base, mode: undefined, target: { ...stream, details: true, origin: same ? target.origin : undefined },
        focus: { at: 'card' } }
    case 'diagram':
      return { ...base, target: { ...stream, origin: same ? target.origin : undefined }, focus: { at: 'diagram' } }
  }
}
