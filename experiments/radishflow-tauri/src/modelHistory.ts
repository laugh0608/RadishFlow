import type { ContinueChoice, Snapshot } from './protocol.ts'
import { versionLabelIssue } from './versionHistory.ts'

export type ModelSummary = {
  unitCount: number
  streamCount: number
  componentIds: string[]
  reviewStreams: string[]
  packageId: string | null
  packageVersion: string | null
  payloadFingerprint: string | null
  methodId: string
  methodVersion: number
}

export type ModelVersion = {
  snapshotId: string
  number: number
  parentSnapshotId: string | null
  name: string
  note: string
  createdAtMs: number
  softwareVersion: string
  writtenWithVersion: string
  sha256: string
  layout: 'available' | 'missing' | 'damaged'
  dependencyMatches: boolean
  inputs: ModelSummary
}

export type ModelDifference = {
  group: string
  label: string
  before: string | null
  after: string | null
  unitId: string | null
  streamId: string | null
}

type Pair = { leftId: string, rightId: string }
export const workingComparison: Pair = { leftId: 'saved', rightId: 'current' }

export type ModelHistory = {
  baseSnapshotId: string
  versions: ModelVersion[]
  current: ModelSummary
  saved: ModelSummary
  currentMatch: number | null
  savedMatch: number | null
  currentEqualsSaved: boolean
  versionId: string | null
  comparison: (Pair & { rows: ModelDifference[] }) | null
}

type Grant = { versionId: string, confirmUpgrade: boolean }
export type ModelHistoryAction =
  | { command: 'compare_model_versions', payload: Pair }
  | { command: 'freeze_model_version', payload: Grant & { name: string, note: string } }
  | { command: 'continue_model_version', payload: Grant & { snapshotId: string, choice: ContinueChoice } }

function exact(value: object, ...keys: string[]) {
  return !!value && typeof value === 'object' && !Array.isArray(value) &&
    Object.keys(value).length === keys.length && keys.every(key => Object.hasOwn(value, key))
}

const text = (value: unknown) => typeof value === 'string' && !!value.trim()
const count = (value: number) => Number.isSafeInteger(value) && value >= 0
const distinct = (ids: string[]) => Array.isArray(ids) && ids.every(text) && new Set(ids).size === ids.length
const knownComponent = (id: string) => ['comp-a', 'comp-b', 'comp-c', 'comp-d'].includes(id)

function validSummary(s: ModelSummary) {
  if (!exact(s, 'unitCount', 'streamCount', 'componentIds', 'reviewStreams', 'packageId', 'packageVersion',
    'payloadFingerprint', 'methodId', 'methodVersion') || !count(s.unitCount) || !count(s.streamCount) ||
    !distinct(s.componentIds) || !s.componentIds.every(knownComponent) || !distinct(s.reviewStreams) ||
    s.reviewStreams.length > s.streamCount || s.methodId !== 'radishflow.acyclic-pr76' || s.methodVersion !== 1) return false
  if (s.packageId === null) return s.packageVersion === null && s.payloadFingerprint === null &&
    !s.componentIds.length && !s.reviewStreams.length
  // Requirements describe this particular version. Availability of the
  // requested contents on this machine is a separate host check.
  return s.packageId === 'synthetic-quaternary-v17' && text(s.packageVersion) &&
    typeof s.payloadFingerprint === 'string' && /^sha256:[a-f0-9]{64}$/.test(s.payloadFingerprint)
}

// Matching inputs must have the same projection. The converse would lose
// changes such as a revised duty or a port connected to a different stream.
function sameSummary(a: ModelSummary, b: ModelSummary) {
  const same = (x: string[], y: string[]) => x.length === y.length && x.every((id, i) => id === y[i])
  return a.unitCount === b.unitCount && a.streamCount === b.streamCount &&
    a.packageId === b.packageId && a.packageVersion === b.packageVersion && a.payloadFingerprint === b.payloadFingerprint &&
    same(a.componentIds, b.componentIds) && same(a.reviewStreams, b.reviewStreams)
}

function validVersion(v: ModelVersion, index: number, ids: Set<string>) {
  if (!exact(v, 'snapshotId', 'number', 'parentSnapshotId', 'name', 'note', 'createdAtMs', 'softwareVersion',
    'writtenWithVersion', 'sha256', 'layout', 'dependencyMatches', 'inputs') || index !== v.number ||
    !text(v.snapshotId) || ids.has(v.snapshotId) || ['saved', 'current'].includes(v.snapshotId) ||
    !count(v.createdAtMs) || !text(v.softwareVersion) || !text(v.writtenWithVersion) ||
    typeof v.name !== 'string' || typeof v.note !== 'string' || versionLabelIssue(v.name, v.note) ||
    !['available', 'missing', 'damaged'].includes(v.layout) || typeof v.sha256 !== 'string' ||
    !/^[a-f0-9]{64}$/.test(v.sha256) || !validSummary(v.inputs) ||
    typeof v.dependencyMatches !== 'boolean' || (!v.dependencyMatches && !v.inputs.packageId)) return false
  return index === 0
    ? v.parentSnapshotId === null && !v.inputs.unitCount && !v.inputs.streamCount && !v.inputs.packageId
    : v.parentSnapshotId !== null && ids.has(v.parentSnapshotId)
}

function validRow(row: ModelDifference) {
  return exact(row, 'group', 'label', 'before', 'after', 'unitId', 'streamId') &&
    text(row.group) && text(row.label) && [row.unitId, row.streamId].every(id => id === null || text(id)) &&
    (row.unitId === null || row.streamId === null) && [row.before, row.after].every(x => x === null || typeof x === 'string') &&
    (row.before !== null || row.after !== null)
}

function validPair(ids: Set<string>, pair: Pair) {
  return pair.leftId !== pair.rightId &&
    [pair.leftId, pair.rightId].every(id => id === 'current' || id === 'saved' || ids.has(id))
}

// Keep a delayed reply attached to its own two column headers.
export function modelRows({ comparison }: ModelHistory, pair: Pair) {
  if (comparison?.leftId === pair.leftId && comparison.rightId === pair.rightId) return comparison.rows
}

export function validModelHistory({ graph, library, controls, package: pkg, close }: Snapshot) {
  const h = library?.modelHistory
  if (!library?.active?.authoring) return h == null
  const { basis, layout, topology } = controls
  // Before v7, a host without modeling history can still project an editor
  // without any version commands. Never infer a grant from an ordinary save.
  const active = library.active
  if (h == null) return basis?.schemaVersion !== 7 && !active.baseVersion && (active.versionCount ?? 1) === 1
  if (!graph || !basis || !layout || !topology ||
      !exact(h, 'baseSnapshotId', 'versions', 'current', 'saved', 'currentMatch', 'savedMatch',
        'currentEqualsSaved', 'versionId', 'comparison') ||
      !Array.isArray(h.versions) || !h.versions.length || h.versions.length !== active.versionCount ||
      (h.versions.length > 1) !== (basis.schemaVersion === 7) ||
      !validSummary(h.current) || !validSummary(h.saved) || typeof h.currentEqualsSaved !== 'boolean' ||
      typeof active.differsFromBase !== 'boolean' || !Array.isArray(graph.units)) return false
  const ids = new Set<string>()
  for (const [index, v] of h.versions.entries()) {
    if (!validVersion(v, index, ids) || v.snapshotId === active.caseId || v.snapshotId === graph.documentId) return false
    ids.add(v.snapshotId)
  }
  if (active.baseVersion === undefined || !count(active.baseVersion) || !ids.has(h.baseSnapshotId) ||
      h.versions[active.baseVersion]?.snapshotId !== h.baseSnapshotId ||
      ![h.currentMatch, h.savedMatch].every(n => n === null || count(n) && n < h.versions.length) ||
      (h.currentEqualsSaved && (h.savedMatch !== h.currentMatch || !sameSummary(h.current, h.saved))) ||
      (h.currentMatch !== null && !sameSummary(h.current, h.versions[h.currentMatch].inputs)) ||
      (h.savedMatch !== null && !sameSummary(h.saved, h.versions[h.savedMatch].inputs)) ||
      (basis.schemaVersion === 7 && (active.differsFromBase !== (h.savedMatch !== active.baseVersion) ||
        active.differsFromV0 !== (h.savedMatch !== 0))) ||
      (!h.currentEqualsSaved && h.currentMatch !== null && h.savedMatch === h.currentMatch)) return false
  const { current, versionId, comparison } = h
  const streams = new Set(graph.streams.map(s => s.id))
  if (current.unitCount !== graph.units.length || current.streamCount !== graph.streams.length ||
      current.packageId !== graph.propertyPackageId || current.componentIds.length !== graph.components.length ||
      graph.components.some(c => !current.componentIds.includes(c.id)) || current.reviewStreams.some(id => !streams.has(id)) ||
      basis.reviews.some(r => !current.reviewStreams.includes(r.streamId))) return false
  if (versionId !== null && (!text(versionId) || ids.has(versionId) || close || controls.phase !== 'idle' || !controls.canEdit ||
      controls.pendingDrafts !== 0 || pkg.candidate || topology.preview || basis.upgradeId ||
      [controls.saveId, controls.historyId, layout.editId, layout.placeId, topology.editId, topology.redoId,
        ...basis.reviews.map(r => r.reviewId)].includes(versionId))) return false
  return comparison === null || (exact(comparison, 'leftId', 'rightId', 'rows') && validPair(ids, comparison) &&
    Array.isArray(comparison.rows) && comparison.rows.every(validRow))
}

export function modelProtection(h: ModelHistory) {
  const next = h.versions.length
  const saved = { label: h.currentEqualsSaved ? '上次保存和当前输入' : '上次保存',
    existing: h.savedMatch !== null, number: h.savedMatch ?? next }
  if (h.currentEqualsSaved) return [saved]
  return [saved, { label: '当前正式输入', existing: h.currentMatch !== null,
    number: h.currentMatch ?? next + (saved.existing ? 0 : 1) }]
}

export function protectModel({ controls, library }: Snapshot) {
  return controls.dirty || !!controls.layout?.dirty || !!library?.active?.differsFromBase
}

export function modelVersionBlock(s: Snapshot) {
  if (s.controls.pendingDrafts) return '请先应用或放弃规格草稿。'
  if (s.package.candidateId) return '请先确认或取消物性包选择。'
  if (s.controls.topology?.preview) return '请先完成拓扑审阅。'
  if (s.controls.phase !== 'idle') return '请等待后台任务结束。'
  if (!s.library?.modelHistory?.versionId || s.close) return '请重新核对当前工程。'
}

export function allowsModelHistory(s: Snapshot, action: ModelHistoryAction, busy: boolean) {
  const h = s.library?.modelHistory
  const schema = s.controls.basis?.schemaVersion
  if (!h || !s.library?.active?.authoring || busy || s.close || !schema || s.package.candidateId ||
      !s.controls.canEdit || s.controls.phase !== 'idle' ||
      s.controls.basis?.upgradeId || s.controls.topology?.preview || !exact(action, 'command', 'payload')) return false
  if (action.command === 'compare_model_versions') {
    return exact(action.payload, 'leftId', 'rightId') &&
      validPair(new Set(h.versions.map(v => v.snapshotId)), action.payload)
  }
  if (!action.payload || !h.versionId || h.versionId !== action.payload.versionId || modelVersionBlock(s)) return false
  if (action.command === 'freeze_model_version') {
    const { name, note, confirmUpgrade } = action.payload
    return h.currentMatch === null && exact(action.payload, 'versionId', 'name', 'note', 'confirmUpgrade') &&
      typeof name === 'string' && typeof note === 'string' && !versionLabelIssue(name, note) && confirmUpgrade === (schema < 7)
  }
  if (action.command !== 'continue_model_version') return false
  const { snapshotId, choice, confirmUpgrade } = action.payload
  return exact(action.payload, 'versionId', 'snapshotId', 'choice', 'confirmUpgrade') &&
    h.versions.some(v => v.snapshotId === snapshotId && v.dependencyMatches) &&
    (protectModel(s) ? choice === 'keep' || choice === 'discard' : choice === 'continue') &&
    confirmUpgrade === (schema < 7 && choice === 'keep' && modelProtection(h).some(row => !row.existing))
}
