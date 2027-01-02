import type { AcceptedResult, GraphView, Snapshot, StreamResult, UnitView } from './protocol.ts'

export const checkLabels = {
  ready: '就绪', missing: '待补全', review: '待复核', draft: '待应用', conflict: '输入冲突', unsupported: '当前不支持',
}

type Check = keyof typeof checkLabels
export type CheckIssue = {
  category: Exclude<Check, 'ready'>
  code: string
  message: string
  unitId: string | null
  port: string | null
  streamId: string | null
  field: 'basis' | 'composition' | 'temperature' | 'pressure' | 'duty' | 'mode' | null
  componentId: string | null
}
export type Preflight = {
  status: Check
  components: Check
  method: Check
  parameters: Check
  binding: Check
  issues: CheckIssue[]
}

function text(value: unknown): value is string {
  return typeof value === 'string' && value.trim().length > 0
}

function check(value: unknown) {
  return text(value) && Object.hasOwn(checkLabels, value)
}

function issueCategory(value: unknown) {
  return value !== 'ready' && check(value)
}

function validIssues(graph: GraphView, report: Preflight) {
  const units = new Map(graph.units.map(u => [u.id, u]))
  const streams = new Set(graph.streams.map(s => s.id))
  const components = new Set(graph.components.map(c => c.id))
  return report.issues.every(row => {
    if (!row || Object.keys(row).length !== 8 || !issueCategory(row.category) || !text(row.code) || !text(row.message) ||
        !['basis', 'composition', 'temperature', 'pressure', 'duty', 'mode', null].includes(row.field)) return false
    const unit = row.unitId && units.get(row.unitId)
    return (row.unitId === null || !!unit) &&
      (row.port === null || !!unit && unit.ports.some(p => p.name === row.port)) &&
      (row.streamId === null || streams.has(row.streamId)) &&
      (row.componentId === null || components.has(row.componentId))
  })
}

function validFractions(fractions: Record<string, number>, components: Set<string>) {
  return !!fractions && typeof fractions === 'object' && !Array.isArray(fractions) &&
    Object.keys(fractions).length === components.size &&
    Object.entries(fractions).every(([id, value]) => components.has(id) && Number.isFinite(value))
}

function validReading(row: StreamResult, components: Set<string>) {
  const optional = (x: number | null) => x === null || Number.isFinite(x)
  if (![row.temperatureK, row.pressurePa, row.totalMolarFlowMolS].every(Number.isFinite) ||
      !optional(row.overallMolarEnthalpyJPerMol) || !validFractions(row.overallMoleFractions, components) ||
      !Array.isArray(row.phases)) return false
  // An outlet with zero flow can have no phases or molar enthalpy.
  const labels = new Set(['overall', 'liquid', 'vapor'])
  return row.phases.every(p => p && labels.delete(p.label) && Number.isFinite(p.phaseFraction) &&
    validFractions(p.moleFractions, components) && optional(p.molarEnthalpyJPerMol))
}

function matchesPorts(unit: UnitView, ids: string[], direction: 'inlet' | 'outlet') {
  const ports = unit.ports.filter(p => p.kind === 'material' && p.direction === direction)
  const expected = new Set(ports.map(p => p.streamId))
  return Array.isArray(ids) && ids.length === ports.length && ids.every(id => text(id) && expected.delete(id))
}

function validReadings(result: AcceptedResult, graph: GraphView) {
  const units = new Map(graph.units.map(u => [u.id, u]))
  const streams = new Set(graph.streams.map(s => s.id))
  const components = new Set(graph.components.map(c => c.id))
  const rows = result.readings
  if (!text(result.resultId) || !Array.isArray(rows?.streams) || !Array.isArray(rows.steps) ||
      rows.steps.length !== units.size || rows.streams.length !== streams.size) return false
  return rows.streams.every(row => row && streams.delete(row.id) && validReading(row, components)) &&
    rows.steps.every(step => {
      const unit = step && units.get(step.unitId)
      if (!unit || !Number.isSafeInteger(step.index) || !matchesPorts(unit, step.consumedStreamIds, 'inlet') ||
          !matchesPorts(unit, step.producedStreamIds, 'outlet')) return false
      units.delete(unit.id)
      const b = step.energyBalance
      return b === null || !!b && [b.inletEnthalpyFlowW, b.outletEnthalpyFlowW, b.heatDutyW,
        b.residualW, b.residualScaleW, b.scaledResidual].every(Number.isFinite)
    })
}

// Rust owns readiness. Validate its projection and membership against the
// assembled snapshot before making a run action or reading visible.
export function validPreflight({ graph, library, controls: c, result, package: pkg, close }: Snapshot) {
  const report = c.preflight
  if (!library?.active?.authoring) return report == null
  if (!graph || !report || Object.keys(report).length !== 6 || !Array.isArray(report.issues) ||
      !check(report.status) || !validIssues(graph, report) || !['auto', 'paused'].includes(c.mode) ||
      typeof c.canPause !== 'boolean' || typeof c.canResume !== 'boolean') return false
  const basis = [report.components, report.method, report.parameters, report.binding]
  if (!basis.every(check) || (report.status === 'ready' ? report.issues.length > 0 :
    !report.issues.some(i => i.category === report.status))) return false
  const locked = !!close || !c.canEdit || !!pkg.candidate || !!c.basis?.upgradeId || !!c.topology?.preview
  const active = c.phase === 'solving' || c.phase === 'verifying'
  const design = c.heaterDesign ?? c.vaporDesign
  const trial = design?.stage === 'trial'
  const explicit = trial || design?.stage === 'forward'
  if (active ? !text(c.runId) || c.mode !== (explicit ? 'paused' : 'auto') || (!trial && !!result) : c.runId !== null) return false
  if (active && (pkg.candidate || c.topology?.preview || c.saveId || c.historyId)) return false
  if (c.drainingTrial !== undefined && (c.drainingTrial !== true || c.phase !== 'draining' ||
      c.mode !== 'paused' || (design && !trial))) return false
  if (c.phase === 'draining' && (result || trial) && !c.drainingTrial) return false
  if (c.reviewingSaved && (c.mode !== 'paused' || result)) return false
  if (c.canPause && (locked || c.mode !== 'auto')) return false
  if (c.canResume && (locked || c.mode !== 'paused' || c.phase !== 'idle' || report.status !== 'ready')) return false
  if (report.status === 'ready' && c.pendingDrafts) return false
  if (report.status === 'ready' || active || result) {
    if (!pkg.bound || !c.basis || c.basis.reviews.length || !basis.every(s => s === 'ready') ||
        !graph.units.length || !graph.streams.length || graph.components.length !== 4 ||
        !['comp-a', 'comp-b', 'comp-c', 'comp-d'].every(id => graph.components.some(c => c.id === id)) ||
        report.issues.some(i => i.category !== 'draft') ||
        (report.status === 'draft' && !c.pendingDrafts)) return false
  }
  return result === null || validReadings(result, graph)
}
