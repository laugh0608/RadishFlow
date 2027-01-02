// Wire format of Studio's pr76_workbench. IDs are opaque strings even when numeric.
import { connectionsByStream, feedOutletOwner } from './materialPorts.ts'
import { validPaste, type PasteEdit, type PastePreview } from './feedPaste.ts'
import { validEquipment, type EquipmentDraftView, type EquipmentEdit } from './equipmentProtocol.ts'
import { validModelHistory, type ModelHistoryAction, type ModelHistory } from './modelHistory.ts'
import { validBasis, type BasisAction, type BasisView } from './basisProtocol.ts'
import { validTopology, type TopologyAction, type TopologyView } from './topologyProtocol.ts'
import { validPreflight, type Preflight } from './preflightProtocol.ts'
import { validVapor, type VaporView, type VaporAction } from './vaporDesign.ts'
import { validHeater, type HeaterAction, type HeaterView } from './heaterDesign.ts'
export type {
  TopologyAction, TopologyView, TopologyPreview, TopologyEdit, TopologyPort, TopologyEnd,
} from './topologyProtocol.ts'
export type { PastePreview } from './feedPaste.ts'
export type { EquipmentDraftView, EquipmentEdit, EquipmentMode, EquipmentTarget } from './equipmentProtocol.ts'
export const PROTOCOL_VERSION = 1

export type FieldKey = 'heaterDuty' | 'feedTemperature' | 'equipment'
export type ApplyIntent = 'apply' | 'dutyEnter'
export type PowerUnit = 'W' | 'kW'
export type FeedTarget = { kind: 'temperature' | 'pressure' | 'flow' } | { kind: 'fraction', componentId: string }
export type FeedEdit = { kind: 'replace', text: string } | { kind: 'switch', unit: string } | { kind: 'restore' }
export type CloseChoice = 'save' | 'discard' | 'return'

export type ContinueChoice = 'keep' | 'discard' | 'continue'

export type ModelKind = 'feed' | 'heater' | 'valve' | 'flash_drum'
export type CanvasPoint = { x: number, y: number }
export type CanvasLayout = {
  editId: string | null
  placeId: string | null
  positions: (CanvasPoint & { unitId: string })[]
  viewport: (CanvasPoint & { zoom: number }) | null
  dirty: boolean
  warning: string | null
}
export type CanvasAction =
  | { command: 'place_unit', payload: CanvasPoint & { placeId: string, kind: ModelKind } }
  | { command: 'move_unit', payload: CanvasPoint & { editId: string, unitId: string } }
  | { command: 'set_viewport', payload: { editId: string, viewport: CanvasLayout['viewport'] } }

export type Action =
  | HeaterAction
  | VaporAction
  | CanvasAction
  | BasisAction
  | ModelHistoryAction
  | TopologyAction
  | { command: 'attach_workbench' }
  | { command: 'get_snapshot' }
  | { command: 'open_sample_copy' }
  | { command: 'open_saved_copy' }
  | { command: 'list_cases' }
  | { command: 'create_case', payload: { name: string } }
  | { command: 'create_blank_case', payload: { name: string } }
  | { command: 'open_case', payload: { caseId: string, previewId: string } }
  | { command: 'preview_fork', payload: { caseId: string, previewId: string } }
  | { command: 'fork_case', payload: { forkId: string, snapshotId: string, name: string } }
  | { command: 'preview_export', payload: { caseId: string, previewId: string } }
  | { command: 'choose_export', payload: { exportId: string, snapshotId: string, disclose: boolean } }
  | { command: 'confirm_export', payload: { confirmationId: string } }
  | { command: 'inspect_delivery' }
  | { command: 'inspect_import' }
  | { command: 'prepare_import', payload: { inspectionId: string, name: string, another: boolean } }
  | { command: 'confirm_import', payload: { confirmationId: string } }
  | { command: 'dismiss_delivery' }
  | { command: 'close_case' }
  | { command: 'select_package' }
  | { command: 'confirm_package', payload: { candidateId: string } }
  | { command: 'confirm_components', payload: { candidateId: string, componentIds: string[] } }
  | { command: 'discard_package', payload: { candidateId: string } }
  | { command: 'update_draft', payload: { draftId: string, field: Exclude<FieldKey, 'equipment'>, text: string } }
  | { command: 'edit_equipment', payload: { draftId: string, unitId: string, edit: EquipmentEdit } }
  | { command: 'edit_feed', payload: { draftId: string, unitId: string, target: FeedTarget, edit: FeedEdit } }
  | { command: 'paste_feed', payload: { draftId: string, unitId: string, streamId: string, edit: PasteEdit } }
  | { command: 'switch_unit', payload: { draftId: string, unit: PowerUnit } }
  | { command: 'apply_draft', payload: { submissionId: string, intent: ApplyIntent } }
  | { command: 'discard_draft', payload: { draftId: string } }
  | { command: 'undo', payload: { historyId: string } }
  | { command: 'pause_auto' }
  | { command: 'resume_auto' }
  | { command: 'cancel_run', payload: { runId: string } }
  | { command: 'save_version', payload: { saveId: string, name: string, note: string } }
  | { command: 'continue_version', payload: { saveId: string, snapshotId: string, choice: ContinueChoice } }
  | { command: 'save_copy', payload: { saveId: string } }
  | { command: 'resolve_close', payload: { closeId: string, choice: CloseChoice } }

export type Request = {
  protocolVersion: typeof PROTOCOL_VERSION
  requestId: string
  sessionId: string
  viewId: string
  action: Action
}

export type Diagnostic = {
  code: string
  message: string
  unitIds: string[]
  streamIds: string[]
  componentIds: string[]
}

export type ComponentView = {
  id: string
  name: string
  formula: string | null
}

export type PortView = {
  name: string
  direction: 'inlet' | 'outlet'
  kind: 'material' | 'energy' | 'information'
  streamId: string | null
}

export type UnitView = {
  id: string
  tag: string
  name: string
  kind: string
  ports: PortView[]
  outletTemperatureK: number | null
  outletPressurePa: number | null
  heatDutyW: number | null
}

export type FeedView = {
  temperatureK: number
  pressurePa: number
  totalMolarFlowMolS: number
  overallMoleFractions: Record<string, number>
}

export type StreamView = {
  id: string
  tag: string
  name: string
  feed: FeedView | null
}

export type GraphView = {
  documentId: string
  revision: number
  propertyPackageId: string | null
  components: ComponentView[]
  units: UnitView[]
  streams: StreamView[]
}

export type FeedCell = {
  text: string
  unit: string
  units: string[]
  applied: string
  dirty: boolean
  error: string | null
}

export type FeedDraftView = {
  unitId: string
  streamId: string
  temperature: FeedCell
  pressure: FeedCell
  flow: FeedCell
  fractions: (FeedCell & { componentId: string })[]
  paste?: PastePreview
  canRevertPaste: boolean
  total: number | null
  normalized: boolean
}

export type DraftView = {
  unitId: string
  feed?: FeedDraftView
  equipment?: EquipmentDraftView
  field: FieldKey
  draftId: string
  submissionId: string | null
  text: string
  unit: string
  dirty: boolean
  canEdit: boolean
  canDutyEnter: boolean
  diagnostic: Diagnostic | null
}

export type PackageSummary = {
  packageId: string
  version: string
  fingerprint: string
  componentIds: string[]
  source: string
  hasEnthalpy: boolean
}

export type PackageView = {
  candidateId: string | null
  candidate: PackageSummary | null
  bound: PackageSummary | null
}

export type Phase =
  | 'idle' | 'opening' | 'picking' | 'checking' | 'confirming'
  | 'solving' | 'verifying' | 'draining' | 'saving' | 'closed'

export type RunMode = 'review' | 'auto' | 'paused'

export type Controls = {
  heaterDesign?: HeaterView
  vaporDesign?: VaporView
  drainingTrial?: boolean
  preflight: Preflight | null
  basis?: BasisView | null
  layout: CanvasLayout | null
  topology: TopologyView | null
  mode: RunMode
  phase: Phase
  runId: string | null
  canPause: boolean
  canResume: boolean
  canSelectPackage: boolean
  canOpen: boolean
  canOpenSaved: boolean
  copyName: string | null
  reviewingSaved: boolean
  canEdit: boolean
  historyId: string | null
  saveId: string | null
  savedSha256: string | null
  dirty: boolean
  pendingDrafts: number
}

export type PhaseView = {
  label: 'overall' | 'liquid' | 'vapor'
  phaseFraction: number
  moleFractions: Record<string, number>
  molarEnthalpyJPerMol: number | null
}

export type StreamResult = FeedView & {
  id: string
  overallMolarEnthalpyJPerMol: number | null
  phases: PhaseView[]
}

export type EnergyBalanceView = {
  inletEnthalpyFlowW: number
  outletEnthalpyFlowW: number
  heatDutyW: number
  residualW: number
  residualScaleW: number
  scaledResidual: number
}

export type StepView = {
  index: number
  unitId: string
  consumedStreamIds: string[]
  producedStreamIds: string[]
  energyBalance: EnergyBalanceView | null
}

export type ResultsView = {
  streams: StreamResult[]
  steps: StepView[]
}

export type AcceptedResult = {
  resultId: string
  readings: ResultsView
}

export type CloseView = {
  closeId: string
  waiting: boolean
  canSave: boolean
  returnToLibrary?: boolean
}

export type CaseCheck = {
  label: string
  status: 'ok' | 'notice' | 'blocked' | 'unknown'
  detail: string
}

export type CaseOrigin = {
  caseId: string
  caseName: string
  snapshotId: string
  number: number
  sha256: string
  softwareVersion: string | null
  writtenWithVersion: string | null
}

export type CaseEntry = {
  authoring: boolean
  origin?: CaseOrigin | null
  externalOrigin?: ExternalOrigin | null
  caseId: string
  name: string
  softwareVersion: string | null
  lastSavedWithVersion: string | null
  savedAtMs: number | null
  generation: number
  differsFromV0: boolean
  baseVersion?: number
  versionCount?: number
  differsFromBase?: boolean
  previewId: string | null
  checks: CaseCheck[]
}

export type VersionInputs = {
  feedPressurePa: number
  pressureSpecified: boolean
  totalMolarFlowMolS: number
  overallMoleFractions: Record<string, number>
  heaterDutyW: number
  feedTemperatureK: number
  temperatureSpecified: boolean
  propertyPackageId: string | null
}

export type CaseVersion = {
  canExportV1: boolean
  snapshotId: string
  number: number
  parentSnapshotId: string | null
  name: string
  note: string
  createdAtMs: number
  softwareVersion: string | null
  writtenWithVersion: string | null
  sha256: string
  inputs: VersionInputs
}

export type HistoryView = {
  baseSnapshotId: string
  versions: CaseVersion[]
  current: VersionInputs
  saved: VersionInputs
  packageVersion: string
  payloadFingerprint: string
}

export type ForkPreview = {
  forkId: string
  caseId: string
  previewId: string
  history: HistoryView
}

export type DeliveryReport = {
  fileSha256: string
  projectSha256: string
  caseSoftwareVersion: string | null
  snapshotSoftwareVersion: string | null
  writtenWithVersion: string | null
  exportedWithVersion: string
  source: { mode: 'hidden' } | { mode: 'direct', caseId: string, caseName: string, snapshotId: string, number: number }
  checks: CaseCheck[]
  compatible: boolean
  inputs: VersionInputs | null
}

export type ExternalOrigin = Omit<DeliveryReport, 'checks' | 'compatible' | 'inputs'> & { manifestSha256: string }

export type ImportPreview = {
  inspectionId: string
  suggestedName: string
  existing: { caseId: string, name: string }[]
}

export type DeliveryView =
  | { kind: 'preview', exportId: string, caseId: string, history: HistoryView }
  | { kind: 'destination', confirmationId: string, number: number, fileName: string, overwrite: boolean, report: DeliveryReport }
  | { kind: 'exported', fileName: string, warning: string | null }
  | { kind: 'inspection', report: DeliveryReport, import: ImportPreview | null }
  | { kind: 'import_confirmation', report: DeliveryReport, confirmationId: string, name: string, another: boolean }

export type LibraryView = {
  delivery?: DeliveryView | null
  fork?: ForkPreview | null
  history?: HistoryView | null
  modelHistory?: ModelHistory | null
  recovery: string | null
  softwareVersion: string
  entries: CaseEntry[]
  active: CaseEntry | null
  loaded: boolean
}

export type Snapshot = {
  graph: GraphView | null
  drafts: DraftView[]
  package: PackageView
  controls: Controls
  result: AcceptedResult | null
  issue: Diagnostic | null
  close: CloseView | null
  library?: LibraryView | null
}

export type Change = {
  [K in keyof Snapshot]-?: { kind: K, value: Required<Snapshot>[K] }
}[keyof Snapshot]

export type Update =
  | { kind: 'snapshot', value: Snapshot }
  | { kind: 'changes', value: Change[] }

export type Outcome = 'accepted' | 'rejected' | 'cancelled'

export type Reply = {
  protocolVersion: typeof PROTOCOL_VERSION
  requestId: string | null
  sessionId: string
  viewId: string
  sequence: number
  outcome: Outcome
  diagnostic: Diagnostic | null
  data: Update | null
}

export type Frame = {
  sessionId: string
  viewId: string
  sequence: number
  snapshot: Snapshot
}

function text(value: unknown) {
  return typeof value === 'string' && value.length > 0
}

function validSource(source: DeliveryReport['source']) {
  if (source?.mode === 'hidden') return Object.keys(source).length === 1
  return source?.mode === 'direct' && Object.keys(source).length === 5 && text(source.caseId) && text(source.caseName) &&
    text(source.snapshotId) && Number.isSafeInteger(source.number) && source.number >= 0
}

function validOrigin(entry: CaseEntry) {
  const origin = entry.externalOrigin
  if (origin == null) return true
  return !entry.origin && Object.keys(origin).length === 8 && validSource(origin.source) &&
    [origin.fileSha256, origin.manifestSha256, origin.projectSha256].every(hash => /^[0-9a-f]{64}$/.test(hash)) &&
    [origin.caseSoftwareVersion, origin.snapshotSoftwareVersion, origin.writtenWithVersion].every(v => v === null || text(v)) &&
    text(origin.exportedWithVersion)
}

function validInputs(inputs: VersionInputs) {
  if (!inputs || ![inputs.feedTemperatureK, inputs.feedPressurePa, inputs.totalMolarFlowMolS,
    inputs.heaterDutyW].every(Number.isFinite) || typeof inputs.pressureSpecified !== 'boolean' ||
    typeof inputs.temperatureSpecified !== 'boolean') return false
  const z = inputs.overallMoleFractions
  return !!z && typeof z === 'object' && !Array.isArray(z) && Object.keys(z).length > 0 &&
    Object.entries(z).every(([id, value]) => text(id) && Number.isFinite(value))
}

function validHistory(history: HistoryView) {
  return Array.isArray(history?.versions) && validInputs(history.current) && validInputs(history.saved) &&
    history.versions.every(v => text(v?.snapshotId) && validInputs(v.inputs) && typeof v.canExportV1 === 'boolean') &&
    history.versions.some(v => v.snapshotId === history.baseSnapshotId)
}

function validFeed(draft: DraftView, graph: GraphView | null) {
  const feed = draft.feed
  if (feed === undefined) return true
  if (!feed || draft.field !== 'feedTemperature' || !text(feed.unitId) || !text(feed.streamId) ||
      !Array.isArray(feed.fractions) || typeof feed.normalized !== 'boolean' ||
      (feed.total !== null && !Number.isFinite(feed.total))) return false
  const ids = new Set(feed.fractions.map(f => f?.componentId))
  if (!graph || !ids.size || ids.size !== feed.fractions.length || ids.size !== graph.components.length ||
      !graph.components.every(c => ids.has(c.id))) return false
  const cells = [feed.temperature, feed.pressure, feed.flow, ...feed.fractions]
  return cells.every(c => c && typeof c.text === 'string' && typeof c.applied === 'string' &&
    typeof c.dirty === 'boolean' && (c.error === null || text(c.error)) && text(c.unit) &&
    Array.isArray(c.units) && c.units.every(text) && c.units.includes(c.unit)) &&
    feed.fractions.every(row => row.unit === feed.fractions[0].unit) &&
    typeof feed.canRevertPaste === 'boolean' && validPaste(feed)
}

export function validPoint(p: CanvasPoint) {
  return !!p && [p.x, p.y].every(n => Number.isFinite(n) && Math.abs(n) <= 1_000_000)
}

export function validViewport(view: CanvasLayout['viewport']) {
  return view === null || (validPoint(view) && Number.isFinite(view.zoom) && view.zoom >= 0.0001 && view.zoom <= 3)
}

// Layout and topology can arrive in either order in a delta. Validate the
// complete pair before React sees a single new coordinate or edit token.
function validLayout({ controls, graph, library, close }: Snapshot) {
  const l = controls.layout
  if (!library?.active?.authoring) return l == null
  if (!l || !graph || !Array.isArray(graph.units) || !graph.units.every(u => text(u?.id)) ||
      !Array.isArray(l.positions) ||
      typeof l.dirty !== 'boolean' || !(l.warning === null || text(l.warning)) || !validViewport(l.viewport)) return false
  if (l.editId !== null && (!text(l.editId) || !controls.canEdit || close || controls.phase !== 'idle')) return false
  if (l.placeId !== null && (!text(l.placeId) || !l.editId || controls.pendingDrafts !== 0)) return false
  const units = new Set(graph.units.map(u => u.id))
  return units.size === graph.units.length && l.positions.every(p =>
    validPoint(p) && text(p.unitId) && units.delete(p.unitId)) && units.size === 0
}

function validDrafts(snapshot: Snapshot) {
  const { drafts, graph } = snapshot
  if (!drafts.length) return true
  if (!graph || !Array.isArray(graph.units)) return false
  const units = new Map(graph.units.map(unit => [unit.id, unit]))
  if (units.size !== graph.units.length) return false
  const ports = drafts.some(d => d?.feed) ? connectionsByStream(graph) : null
  if (ports && ports.size !== graph.streams.length) return false
  const owners = new Set<string>()
  const tokens = new Set<string>()
  for (const d of drafts) {
    if (!d || !text(d.unitId) || owners.has(d.unitId) || typeof d.draftId !== 'string' ||
        (!d.draftId && (d.canEdit || d.dirty || d.submissionId != null))) return false
    owners.add(d.unitId)
    for (const id of [d.draftId, d.submissionId]) {
      if (!id) continue
      if (!text(id) || tokens.has(id)) return false
      tokens.add(id)
    }
    const unit = units.get(d.unitId)
    const authoring = snapshot.library?.active?.authoring
    if (d.field === 'equipment') {
      if (!authoring || !unit || !validEquipment(d, unit)) return false
      continue
    }
    const kind = d.field === 'feedTemperature' ? 'feed' : d.field === 'heaterDuty' && !authoring ? 'heater' : undefined
    if (!kind || d.equipment !== undefined || unit?.kind !== kind || !validFeed(d, graph)) return false
    if (d.feed && (d.feed.unitId !== d.unitId || feedOutletOwner(ports?.get(d.feed.streamId) ?? [])?.id !== d.unitId)) {
      return false
    }
  }
  return true
}

function validDelivery(view: DeliveryView) {
  const file = (name: string) => text(name) && !name.includes('/')
  switch (view.kind) {
    case 'preview':
      return text(view.caseId) && text(view.exportId) && validHistory(view.history)
    case 'exported':
      return file(view.fileName) && (view.warning === null || text(view.warning))
    case 'inspection':
    case 'import_confirmation':
    case 'destination': {
      if (view.kind === 'destination' && (!text(view.confirmationId) || !file(view.fileName) ||
        !Number.isSafeInteger(view.number) || view.number < 0 ||
        typeof view.overwrite !== 'boolean')) return false
      const report = view.report
      if (!report || !Array.isArray(report.checks) || !report.checks.length ||
        typeof report.compatible !== 'boolean' || !text(report.fileSha256) || !text(report.projectSha256) ||
        !text(report.exportedWithVersion) || (report.compatible && !report.inputs) ||
        (report.inputs != null && !validInputs(report.inputs))) return false
      if (!validSource(report.source)) return false
      if (view.kind === 'destination') return true
      if (view.kind === 'inspection' && view.import == null) return true
      if (!report.compatible || !report.checks.every(row => row.status === 'ok' || row.status === 'notice')) return false
      if (view.kind === 'import_confirmation') {
        return text(view.confirmationId) && text(view.name) && typeof view.another === 'boolean'
      }
      const plan = view.import
      return !!plan && text(plan.inspectionId) && text(plan.suggestedName) && Array.isArray(plan.existing) &&
        plan.existing.every(item => text(item.caseId) && text(item.name)) &&
        new Set(plan.existing.map(item => item.caseId)).size === plan.existing.length
    }
    default:
      return false
  }
}

function assertSections(snapshot: Snapshot) {
  if (!snapshot || !Array.isArray(snapshot.drafts) || !snapshot.package || !snapshot.controls ||
      snapshot.graph === undefined || snapshot.result === undefined ||
      snapshot.issue === undefined || snapshot.close === undefined) {
    throw new Error('工作台缺少视图区段，请重新获取快照。')
  }
  const { library } = snapshot
  if (!validDrafts(snapshot)) throw new Error('设备或进料规格不完整，请重新获取快照。')
  if ((library?.history && !validHistory(library.history)) || (library?.fork && !validHistory(library.fork.history))) {
    throw new Error('进料或版本数据不完整，请重新获取快照。')
  }
  if (library && library.recovery !== null && typeof library.recovery !== 'string') {
    throw new Error('案例库恢复提示格式异常，请重新获取快照。')
  }
  if (library?.delivery != null && !validDelivery(library.delivery)) {
    throw new Error('案例交付预览格式异常，请重新获取快照。')
  }
  if ((library?.active && typeof library.active.authoring !== 'boolean') ||
      library?.entries?.some(entry => typeof entry?.authoring !== 'boolean')) {
    throw new Error('案例类型不明确，请重新获取快照。')
  }
  if (!validBasis(snapshot) || !validModelHistory(snapshot) || (library?.active?.authoring && (library.history != null ||
      library.delivery != null || library.fork != null))) {
    throw new Error('建模案例能力不匹配，请重新获取快照。')
  }
  if (!validLayout(snapshot)) throw new Error('画布布局与当前工程不匹配，请重新获取快照。')
  if (!validTopology(snapshot)) throw new Error('拓扑审阅与当前工程不匹配，请重新获取快照。')
  if (!validPreflight(snapshot)) throw new Error('建模计算能力不匹配，请重新获取快照。')
  if (!validVapor(snapshot)) throw new Error('气量任务与当前工况不匹配，请重新获取快照。')
  if (!validHeater(snapshot)) throw new Error('加热器任务与当前工况不匹配，请重新获取快照。')
  if ((library?.active && !validOrigin(library.active)) || library?.entries?.some(entry => !validOrigin(entry))) {
    throw new Error('外部案例来源记录异常，请重新获取快照。')
  }
}

// Channels may deliver multiple replies for a request, or none of its IDs
// on a background update. Sequence is scoped to a view, including across Open.
export function receive(previous: Frame | null, reply: Reply): Frame {
  const { sessionId, viewId, sequence, data } = reply
  if (previous && previous.viewId !== viewId) return previous
  if (reply.protocolVersion !== PROTOCOL_VERSION || !viewId || !sessionId ||
      !Number.isSafeInteger(sequence) || sequence < 1) {
    throw new Error('工作台协议或视图身份已失效，请重新连接。')
  }
  if (previous && sequence <= previous.sequence) return previous
  if (data?.kind === 'snapshot') {
    assertSections(data.value)
    return { sessionId, viewId, sequence, snapshot: data.value }
  }
  if (!previous || previous.sessionId !== sessionId || sequence !== previous.sequence + 1 ||
      data?.kind !== 'changes' || !Array.isArray(data.value)) {
    throw new Error('工作台增量缺失或不属于当前工程，请重新获取快照。')
  }

  // Each value replaces its entire section. Never merge a new result into an old one.
  const snapshot = { ...previous.snapshot }
  for (const change of data.value) {
    if (change.value === undefined) throw new Error('工作台增量缺少区段内容。')
    switch (change.kind) {
      case 'graph': snapshot.graph = change.value; break
      case 'drafts': snapshot.drafts = change.value; break
      case 'package': snapshot.package = change.value; break
      case 'controls': snapshot.controls = change.value; break
      case 'result': snapshot.result = change.value; break
      case 'issue': snapshot.issue = change.value; break
      case 'close': snapshot.close = change.value; break
      case 'library': snapshot.library = change.value; break
      default: throw new Error('工作台增量包含未知区段。')
    }
  }
  assertSections(snapshot)
  // In this protocol a Graph delta replaces committed inputs, including
  // plan-only edits whose revision can be unchanged.
  if (snapshot.controls.preflight && snapshot.graph !== previous.snapshot.graph &&
      snapshot.result && snapshot.result.resultId === previous.snapshot.result?.resultId) {
    throw new Error('工程输入已改变，旧结果不能沿用。')
  }
  return { sessionId, viewId, sequence, snapshot }
}
