import { allowsDesign, text, validBalance, validDialog, type HeaterFields, type HeaterView, type Request } from './heaterDesign.ts'
import type { Diagnostic, Snapshot, StreamResult, UnitView } from './protocol.ts'

export type VaporAction = { command: 'vapor_design', payload: Request }
type Check = {
  beforeW: number, targetMolS: number, lowerW: number, upperW: number,
  outletPressurePa: number | null, fingerprint: string
}
export type VaporEvidence = {
  actualMolS: number, residualMolS: number, componentMolS: number, energyW: number, scaled: number
}
type Candidate = {
  dutyW: number, method: string, fingerprint: string, samples: number,
  searchResidualMolS: number, evidence: VaporEvidence
}
type Verdict = { resultId: string, met: boolean | null, evidence: VaporEvidence | null }
export type Checkpoint =
  | { kind: 'load' | 'search' | 'verifySearch' | 'receive' }
  | { kind: 'probe' | 'replay' | 'verifyReplay', dutyW: number }
type Progress = {
  stage: Checkpoint, completed: number, last: { dutyW: number, residualMolS: number } | null
}
type Failure = { stage: Checkpoint, diagnostic: Diagnostic, samples: number | null }
export type VaporView = {
  taskId: string, actionId: string, unitId: string, heaterId: string, streamId: string, liquidId: string,
  observedResultId: string | null, observedMolS: number | null, fields: HeaterFields,
  stage: HeaterView['stage'], message: string | null, check: Check | null, progress: Progress | null,
  failure: Failure | null, trial: Candidate | null, forward: Verdict | null
}

const tolerance = 1e-8
const count = (n: number) => Number.isSafeInteger(n) && n >= 0 && n <= 73
const inBounds = (q: number, c: Check) => Number.isFinite(q) && q >= c.lowerW && q <= c.upperW

export function products(u: UnitView) {
  if (u.kind !== 'flash_drum' || u.outletTemperatureK !== null) return
  const ports = u.ports.filter(p => p.kind === 'material' && p.direction === 'outlet')
  const vapor = ports.find(p => p.name === 'vapor')?.streamId
  const liquid = ports.find(p => p.name === 'liquid')?.streamId
  if (ports.length === 2 && vapor && liquid && vapor !== liquid) return { vapor, liquid }
}

function phase(row: StreamResult, label: 'liquid' | 'vapor') {
  return row.totalMolarFlowMolS > 0 && row.phases.length === 2 &&
    row.phases.some(p => p.label === label && p.phaseFraction === 1) &&
    row.phases.some(p => p.label === 'overall' && p.phaseFraction === 1)
}

export function vaporReading(s: Snapshot, drum: UnitView) {
  const outlets = products(drum)
  const result = s.result?.readings
  if (!outlets || !result) return
  const step = result.steps.find(p => p.unitId === drum.id)
  if (!step || step.producedStreamIds.length !== 2 ||
      ![outlets.vapor, outlets.liquid].every(id => step.producedStreamIds.includes(id))) return
  const gas = result.streams.find(row => row.id === outlets.vapor)
  const liquid = result.streams.find(row => row.id === outlets.liquid)
  if (gas && liquid && phase(gas, 'vapor') && phase(liquid, 'liquid') &&
      gas.temperatureK === liquid.temperatureK && gas.pressurePa === liquid.pressurePa) return gas
}

export function allowsVapor(s: Snapshot, op: Request) {
  return allowsDesign(s, op, true, products, vaporReading)
}

function checkpoint(p: Checkpoint, c: Check) {
  if (!p) return false
  if ('dutyW' in p) return Object.keys(p).length === 2 && inBounds(p.dutyW, c) &&
    ['probe', 'replay', 'verifyReplay'].includes(p.kind)
  return Object.keys(p).length === 1 && ['load', 'search', 'verifySearch', 'receive'].includes(p.kind)
}

function validProgress(p: Progress, c: Check) {
  if (!p || !checkpoint(p.stage, c) || !count(p.completed) ||
      ['search', 'receive'].includes(p.stage.kind) || Object.keys(p).length !== 3) return false
  if (p.completed === 0) return p.last === null && !['replay', 'verifyReplay'].includes(p.stage.kind)
  return p.stage.kind !== 'load' && !!p.last && Object.keys(p.last).length === 2 &&
    inBounds(p.last.dutyW, c) && Number.isFinite(p.last.residualMolS)
}

function validFailure(d: VaporView, f: Failure) {
  const x = f?.diagnostic
  return !!x && d.stage === 'ready' && !!d.check && checkpoint(f.stage, d.check) &&
    (f.samples === null || count(f.samples)) && text(x.code) && x.message === d.message && text(d.message) &&
    [x.unitIds, x.streamIds, x.componentIds].every(ids => Array.isArray(ids) && ids.every(text)) &&
    x.unitIds.includes(d.heaterId) && x.unitIds.includes(d.unitId) &&
    x.streamIds.includes(d.streamId) && x.streamIds.includes(d.liquidId)
}

function evidence(e: VaporEvidence, target: number) {
  return !!e && validBalance(e) && Number.isFinite(e.actualMolS) && Number.isFinite(e.residualMolS) &&
    e.actualMolS > 0 && e.residualMolS === e.actualMolS - target
}

// Rust selects the dependency and owns acceptance. Check the projected identities
// against the assembled frame before presenting an operation or a verdict.
export function validVapor(s: Snapshot) {
  const c = s.controls
  const d = c.vaporDesign
  if (d === undefined) return true
  if (!validDialog(s, d) || !s.graph || c.heaterDesign !== undefined) return false
  const drum = s.graph.units.find(u => u.id === d.unitId)
  const heater = s.graph.units.find(u => u.id === d.heaterId)
  const outlets = drum && products(drum)
  if (!drum || !outlets || outlets.vapor !== d.streamId || outlets.liquid !== d.liquidId ||
      ![d.streamId, d.liquidId].every(id => s.graph?.streams.some(row => row.id === id)) ||
      heater?.kind !== 'heater') return false
  const { stage, check, trial, forward, progress, failure } = d
  const adopted = ['adopted', 'forward', 'reviewed'].includes(stage)
  if (failure !== null && !validFailure(d, failure)) return false
  if (progress !== null && (stage !== 'trial' || c.phase !== 'solving' || !check || !validProgress(progress, check))) return false
  if (d.observedMolS === null ? d.observedResultId !== null :
    !Number.isFinite(d.observedMolS) || d.observedMolS <= 0 || !text(d.observedResultId) ||
    (!adopted && stage !== 'blocked' && (d.observedResultId !== s.result?.resultId ||
      vaporReading(s, drum)?.totalMolarFlowMolS !== d.observedMolS))) return false
  if (stage === 'draft' || stage === 'blocked') return (stage !== 'blocked' || !!d.message) &&
    check === null && trial === null && forward === null
  if (!check || ![check.targetMolS, check.beforeW, check.lowerW, check.upperW].every(Number.isFinite) ||
      check.targetMolS <= 0 || check.lowerW >= check.upperW || check.outletPressurePa !== heater.outletPressurePa ||
      heater.outletTemperatureK !== null || (!adopted && heater.heatDutyW !== check.beforeW) ||
      !text(check.fingerprint) || check.fingerprint !== s.package.bound?.fingerprint || c.preflight?.status !== 'ready' ||
      (stage !== 'ready' && c.mode !== 'paused')) return false
  if (stage === 'ready' || stage === 'trial') return trial === null && forward === null
  if (!trial || !text(trial.method) || trial.fingerprint !== check.fingerprint || !inBounds(trial.dutyW, check) ||
      !count(trial.samples) || !trial.samples || !Number.isFinite(trial.searchResidualMolS) ||
      Math.abs(trial.searchResidualMolS) > tolerance || !evidence(trial.evidence, check.targetMolS) ||
      Math.abs(trial.evidence.residualMolS) > tolerance || (adopted && trial.dutyW !== heater.heatDutyW)) return false
  if (stage === 'adopted' && s.result && trial.dutyW !== check.beforeW) return false
  if (stage !== 'reviewed') return forward === null
  if (!forward || !s.result || forward.resultId !== s.result.resultId || forward.resultId === d.observedResultId) return false
  if (forward.evidence === null) return forward.met === null && !!d.message
  const e = forward.evidence
  return evidence(e, check.targetMolS) && vaporReading(s, drum)?.totalMolarFlowMolS === e.actualMolS &&
    forward.met === (Math.abs(e.residualMolS) <= tolerance)
}
