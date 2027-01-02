import type { Snapshot, UnitView } from './protocol.ts'

export type HeaterFields = { target: string, lower: string, upper: string }
export type HeaterStep = 'edit' | 'trial' | 'preview' | 'dismiss' | 'adopt' | 'forward' | 'close'
type Reading = { resultId: string, streamId: string }
export type Request =
  | { kind: 'open', unitId: string, reading: Reading | null }
  | { kind: 'check', actionId: string, fields: HeaterFields }
  | { kind: 'step', actionId: string, step: HeaterStep }
export type HeaterAction = { command: 'heater_design', payload: Request }

type Check = { beforeW: number, targetK: number, lowerW: number, upperW: number, outletPressurePa: number | null }
export type Evidence = { actualK: number, residualK: number, componentMolS: number, energyW: number, scaled: number }
type Candidate = { dutyW: number, method: string, fingerprint: string, temperaturePassK: number, evidence: Evidence }
type Verdict = { resultId: string, met: boolean | null, evidence: Evidence | null }
export type HeaterView = {
  taskId: string
  actionId: string
  unitId: string
  streamId: string
  observedK: number | null
  fields: HeaterFields
  stage: 'draft' | 'ready' | 'trial' | 'candidate' | 'preview' | 'adopted' | 'forward' | 'reviewed' | 'blocked'
  message: string | null
  check: Check | null
  trial: Candidate | null
  forward: Verdict | null
}

const steps: Record<HeaterView['stage'], HeaterStep[]> = {
  draft: ['close'], ready: ['close', 'edit', 'trial'], trial: [],
  candidate: ['close', 'edit', 'preview'], preview: ['dismiss', 'adopt', 'close'],
  adopted: ['close', 'forward'], forward: [], reviewed: ['close'], blocked: ['close'],
}

export function text(value: unknown) {
  return typeof value === 'string' && value.trim().length > 0
}
function validFields(f: HeaterFields) {
  return !!f && Object.keys(f).length === 3 && [f.target, f.lower, f.upper].every(
    t => typeof t === 'string' && new TextEncoder().encode(t).length <= 1024)
}

export function outlet(unit: UnitView) {
  const ports = unit.ports.filter(p => p.kind === 'material' && p.direction === 'outlet')
  return unit.kind === 'heater' && ports.length === 1 && ports[0].name === 'outlet' ? ports[0].streamId : null
}

export function observation(s: Snapshot, unit: UnitView) {
  const result = s.result
  const id = outlet(unit)
  if (!result || !id || !result.readings.steps.some(step =>
    step.unitId === unit.id && step.producedStreamIds.length === 1 && step.producedStreamIds[0] === id)) return
  return result.readings.streams.find(row => row.id === id && row.totalMolarFlowMolS > 0 && row.temperatureK > 0)
}

export function allowsDesign(s: Snapshot, op: Request, vapor: boolean,
  outlet: (u: UnitView) => unknown, observe: (s: Snapshot, u: UnitView) => { id: string } | undefined) {
  const c = s.controls
  const d = vapor ? c.vaporDesign : c.heaterDesign
  const other = vapor ? c.heaterDesign : c.vaporDesign
  if (other || !s.library?.active?.authoring || !s.graph || !op || s.close || !c.canEdit || c.phase !== 'idle' ||
      c.pendingDrafts || c.reviewingSaved || c.basis?.upgradeId || c.topology?.preview || s.package.candidate ||
      s.library.delivery || Object.keys(op).length !== 3) return false
  if (op.kind === 'open') {
    const u = s.graph.units.find(item => item.id === op.unitId)
    if (d || !u || !outlet(u)) return false
    const r = op.reading
    return r === null || !!r && Object.keys(r).length === 2 && s.result?.resultId === r.resultId &&
      observe(s, u)?.id === r.streamId && text(r.streamId)
  }
  if (!d || op.actionId !== d.actionId) return false
  if (op.kind === 'check') return d.stage === 'draft' && validFields(op.fields)
  return op.kind === 'step' && steps[d.stage].includes(op.step)
}

export function allowsHeater(s: Snapshot, op: Request) {
  return allowsDesign(s, op, false, outlet, observation)
}

export function validBalance(e: Pick<Evidence, 'componentMolS' | 'energyW' | 'scaled'>) {
  return [e.componentMolS, e.energyW, e.scaled].every(Number.isFinite) &&
    e.componentMolS >= 0 && e.componentMolS <= 1e-10 && e.energyW >= 0 && e.energyW <= 1e-6 &&
    e.scaled >= 0 && e.scaled <= 1e-10
}

export function validDialog(s: Snapshot, d: Pick<HeaterView,
  'taskId' | 'actionId' | 'streamId' | 'stage' | 'fields' | 'message'>) {
  const c = s.controls
  if (!d || !s.library?.active?.authoring || !s.graph || s.close || c.pendingDrafts || c.reviewingSaved ||
      s.package.candidate || c.topology?.preview || c.basis?.upgradeId || !c.canEdit ||
      !text(d.taskId) || !text(d.actionId) || !text(d.streamId) || !validFields(d.fields) ||
      !Object.hasOwn(steps, d.stage) || !(d.message === null || text(d.message))) return false
  if (d.stage === 'trial') return c.phase === 'solving' || c.phase === 'draining'
  return d.stage === 'forward' ? ['solving', 'verifying', 'draining'].includes(c.phase) : c.phase === 'idle'
}

function validEvidence(e: Evidence, target: number) {
  return !!e && validBalance(e) && Number.isFinite(e.actualK) && Number.isFinite(e.residualK) &&
    e.actualK > 0 && e.residualK === e.actualK - target
}

// Validate the complete projection after applying each delta. Trial readings
// can coexist with an older formal result, but may never stand in for it.
export function validHeater(s: Snapshot) {
  const c = s.controls
  const d = c.heaterDesign
  if (d === undefined) return true
  if (!validDialog(s, d) || c.vaporDesign !== undefined) return false
  const u = s.graph?.units.find(item => item.id === d.unitId)
  if (!u || outlet(u) !== d.streamId || !s.graph?.streams.some(row => row.id === d.streamId)) return false
  const { stage, trial, check, forward } = d
  const adopted = ['adopted', 'forward', 'reviewed'].includes(stage)
  if (d.observedK !== null && (!Number.isFinite(d.observedK) || d.observedK <= 0 ||
      (!adopted && stage !== 'blocked' && observation(s, u)?.temperatureK !== d.observedK))) return false
  if (stage === 'blocked') return !!d.message && !forward
  if (stage === 'draft') return check === null && trial === null && forward === null
  if (!check || ![check.beforeW, check.targetK, check.lowerW, check.upperW].every(Number.isFinite) ||
      check.targetK <= 0 || check.lowerW >= check.upperW || check.outletPressurePa !== u.outletPressurePa ||
      !s.package.bound || c.preflight?.status !== 'ready' || u.outletTemperatureK !== null ||
      (!adopted && u.heatDutyW !== check.beforeW)) return false
  if (stage !== 'ready' && c.mode !== 'paused') return false
  if (stage === 'ready' || stage === 'trial') return trial === null && forward === null
  if (!trial || !text(trial.method) || trial.fingerprint !== s.package.bound.fingerprint ||
      !Number.isFinite(trial.dutyW) || trial.dutyW < check.lowerW || trial.dutyW > check.upperW ||
      !Number.isFinite(trial.temperaturePassK) || Math.abs(trial.temperaturePassK - check.targetK) > 1e-4 ||
      !validEvidence(trial.evidence, check.targetK) || Math.abs(trial.evidence.residualK) > 1e-4 ||
      (adopted && u.heatDutyW !== trial.dutyW)) return false
  if (stage === 'adopted' && s.result && check.beforeW !== trial.dutyW) return false
  if (stage !== 'reviewed') return forward === null
  if (!s.result || !forward || forward.resultId !== s.result.resultId) return false
  if (forward.evidence === null) return forward.met === null && !!d.message
  const e = forward.evidence
  return validEvidence(e, check.targetK) && observation(s, u)?.temperatureK === e.actualK &&
    forward.met === (Math.abs(e.residualK) <= 1e-4)
}
