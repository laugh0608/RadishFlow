// Only Rust prepares a reviewed transaction. UI actions address existing
// objects by kind + ID, and a confirmation carries no mutable input.
import type { Action, GraphView, PortView, Snapshot } from './protocol.ts'
import { materialPorts } from './materialPorts.ts'

export type TopologyPort = { unitId: string, port: string }
export type TopologyEnd = 'source' | 'sink' | 'both'
export type TopologyEdit =
  | { kind: 'connect', source: TopologyPort, sink: TopologyPort | null }
  | { kind: 'bind', streamId: string, source: TopologyPort, sink: TopologyPort | null }
  | { kind: 'disconnect', streamId: string, end: TopologyEnd }
  | { kind: 'delete_stream', streamId: string }
  | { kind: 'delete_unit', unitId: string }

export type TopologyAction =
  | { command: 'preview_topology', payload: { editId: string, edit: TopologyEdit } }
  | { command: 'confirm_topology', payload: { previewId: string } }
  | { command: 'cancel_topology', payload: { previewId: string } }
  | { command: 'redo', payload: { redoId: string } }

export type TopologyPreview = {
  previewId: string
  edit: TopologyEdit
  summary: string
  impact: string[]
  streamId: string | null
}

export type TopologyView = {
  editId: string | null
  redoId: string | null
  preview: TopologyPreview | null
}

function text(value: unknown): value is string {
  return typeof value === 'string' && value.trim().length > 0
}

function shape(value: object, ...keys: string[]) {
  return !!value && typeof value === 'object' && !Array.isArray(value) &&
    Object.keys(value).length === keys.length && keys.every(key => Object.hasOwn(value, key))
}

function validBindings(graph: GraphView) {
  if (!Array.isArray(graph.streams) || !graph.streams.every(stream => text(stream?.id))) return false
  const streams = new Set(graph.streams.map(s => s.id))
  if (streams.size !== graph.streams.length) return false
  const bound = { inlet: new Set<string>(), outlet: new Set<string>() }
  for (const unit of graph.units) {
    if (!Array.isArray(unit.ports)) return false
    const ports = new Set<string>()
    for (const port of unit.ports) {
      if (!text(port?.name) || ports.has(port.name)) return false
      ports.add(port.name)
      const { kind, direction, streamId } = port
      if (direction !== 'inlet' && direction !== 'outlet') return false
      if (kind !== 'material' && kind !== 'energy' && kind !== 'information') return false
      if (streamId === null) continue
      if (kind !== 'material' || !streams.has(streamId) || bound[direction].has(streamId)) return false
      bound[direction].add(streamId)
    }
  }
  return true
}

function endpoint(graph: GraphView, target: TopologyPort, direction: PortView['direction']) {
  if (!shape(target, 'unitId', 'port')) return
  return graph.units.find(u => u.id === target.unitId)?.ports
    .find(p => p.name === target.port && p.kind === 'material' && p.direction === direction)
}

// Validate the request shape and references. The host checks whether an edit
// is legal (occupied port, dependency cycle, changed plan, etc.) on a clone.
function validEdit(graph: GraphView, edit: TopologyEdit) {
  if (!edit || typeof edit !== 'object') return false
  if ('streamId' in edit && !graph.streams.some(s => s.id === edit.streamId)) return false
  switch (edit.kind) {
    case 'connect':
    case 'bind':
      return (edit.kind === 'connect' ? shape(edit, 'kind', 'source', 'sink')
        : shape(edit, 'kind', 'source', 'sink', 'streamId')) && !!endpoint(graph, edit.source, 'outlet') &&
        (edit.sink === null || !!endpoint(graph, edit.sink, 'inlet'))
    case 'disconnect':
      return shape(edit, 'kind', 'streamId', 'end') && ['source', 'sink', 'both'].includes(edit.end)
    case 'delete_stream':
      return shape(edit, 'kind', 'streamId')
    case 'delete_unit':
      return shape(edit, 'kind', 'unitId') && graph.units.some(u => u.id === edit.unitId)
    default:
      return false
  }
}

function validPreview(graph: GraphView, preview: TopologyPreview) {
  if (!shape(preview, 'previewId', 'edit', 'summary', 'impact', 'streamId') ||
      !text(preview.previewId) || !text(preview.summary) ||
      !Array.isArray(preview.impact) || !preview.impact.length || !preview.impact.every(text) ||
      !validEdit(graph, preview.edit)) return false
  const { edit, streamId } = preview
  if (edit.kind === 'delete_unit') return streamId === null
  if (!text(streamId)) return false
  if (edit.kind === 'connect') {
    if (graph.streams.some(s => s.id === streamId)) return false
  } else if (edit.streamId !== streamId) return false
  if (edit.kind === 'delete_stream') return true
  const ports = materialPorts(graph, streamId)
  if (edit.kind === 'disconnect') {
    if (edit.end === 'both') return ports.length > 0
    return ports.some(p => p.port.direction === (edit.end === 'source' ? 'outlet' : 'inlet'))
  }
  if (edit.source.unitId === edit.sink?.unitId) return false
  const source = endpoint(graph, edit.source, 'outlet')!
  const sink = edit.sink && endpoint(graph, edit.sink, 'inlet')!
  if ((source.streamId !== null && source.streamId !== streamId) ||
      (sink && sink.streamId !== null && sink.streamId !== streamId)) return false
  if (!sink && ports.some(p => p.port.direction === 'inlet')) return false
  // An entirely loose stream can acquire both ends. A bound stream can
  // only add or change a single end, always keeping the other one fixed.
  const sourceChanged = source.streamId !== streamId
  const sinkChanged = sink !== null && sink.streamId !== streamId
  return !ports.length || sourceChanged !== sinkChanged
}

export function validTopology({ library, controls, graph, close, package: pkg }: Snapshot) {
  const { topology: t, layout } = controls
  if (!library?.active?.authoring) return t == null
  if (!graph || !layout || !validBindings(graph) || !t || !shape(t, 'editId', 'redoId', 'preview')) return false
  const grants = [t.editId, t.redoId, layout.editId, layout.placeId, controls.historyId, controls.saveId]
    .filter(id => id != null)
  if (!grants.every(text) || new Set(grants).size !== grants.length) return false
  if (t.preview !== null) {
    return controls.phase === 'idle' && controls.canEdit && !close && controls.pendingDrafts === 0 &&
      t.editId === null && t.redoId === null && layout.editId === null && layout.placeId === null &&
      controls.saveId === null && controls.historyId === null && validPreview(graph, t.preview)
  }
  if (!controls.canEdit || controls.phase !== 'idle' || close || controls.pendingDrafts !== 0 ||
      pkg.candidateId || controls.basis?.upgradeId) {
    return t.editId === null && t.redoId === null && controls.historyId == null
  }
  return !!layout.placeId && text(t.editId) && (t.redoId === null || text(t.redoId))
}

export function allowsTopology(snapshot: Snapshot, action: Action, busy: boolean) {
  const { controls, library, graph, close } = snapshot
  const t = controls.topology
  const ready = !busy && !!graph && !!library?.active?.authoring && !!t && !close &&
    controls.canEdit && controls.pendingDrafts === 0 && controls.phase === 'idle'
  switch (action.command) {
    case 'get_snapshot':
    case 'resolve_close':
      return true
    case 'preview_topology':
      return ready && !!t.editId && !t.preview && shape(action, 'command', 'payload') &&
        shape(action.payload, 'editId', 'edit') && t.editId === action.payload.editId &&
        validEdit(graph, action.payload.edit)
    case 'confirm_topology':
    case 'cancel_topology':
      return ready && !!t.preview && shape(action, 'command', 'payload') &&
        shape(action.payload, 'previewId') && t.preview.previewId === action.payload.previewId
    case 'redo':
      return ready && !!t.redoId && !t.preview && shape(action, 'command', 'payload') &&
        shape(action.payload, 'redoId') && t.redoId === action.payload.redoId
    case 'undo':
      return !library?.active?.authoring || (ready && !!t.editId && !t.preview && !!controls.historyId &&
        shape(action, 'command', 'payload') && shape(action.payload, 'historyId') &&
        controls.historyId === action.payload.historyId)
    default:
      return !t?.preview
  }
}
