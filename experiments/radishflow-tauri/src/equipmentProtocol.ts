import type { Action, DraftView, FeedCell, FeedEdit, ModelKind, UnitView } from './protocol.ts'

export type EquipmentMode = 'unspecified' | 'temperature' | 'duty' | 'pressure' | 'adiabatic'
export type EquipmentTarget = 'temperature' | 'pressure' | 'duty'
export type EquipmentEdit =
  | { kind: 'mode', mode: EquipmentMode }
  | { kind: 'cell', target: EquipmentTarget, edit: FeedEdit }

export type EquipmentDraftView = {
  unitId: string
  kind: Exclude<ModelKind, 'feed'>
  mode: EquipmentMode
  appliedMode: EquipmentMode
  pressure: FeedCell
  temperature: FeedCell | null
  duty: FeedCell | null
  inletPressurePa: number | null
  effectivePressurePa: number | null
}

function modeFor(kind: string, mode: EquipmentMode) {
  switch (kind) {
    case 'heater': return mode === 'unspecified' || mode === 'temperature' || mode === 'duty'
    case 'valve': return mode === 'pressure'
    case 'flash_drum': return mode === 'unspecified' || mode === 'temperature' || mode === 'adiabatic'
    default: return false
  }
}

function shape(value: object, ...keys: string[]) {
  return !!value && typeof value === 'object' && !Array.isArray(value) &&
    Object.keys(value).length === keys.length && keys.every(key => Object.hasOwn(value, key))
}

function positiveOrNull(value: number | null) {
  return value === null || (Number.isFinite(value) && value > 0)
}

function cell(value: FeedCell | null, si: string) {
  return !!value && shape(value, 'text', 'unit', 'units', 'applied', 'dirty', 'error') &&
    typeof value.text === 'string' && typeof value.applied === 'string' && typeof value.dirty === 'boolean' &&
    (value.error === null || typeof value.error === 'string' && value.error.length > 0) &&
    Array.isArray(value.units) && value.units.every(u => typeof u === 'string' && u.length > 0) &&
    new Set(value.units).size === value.units.length && value.units.includes(si) && value.units.includes(value.unit)
}

// A draft delta may arrive without a graph delta. Never display a mode as
// applied when the corresponding document or plan value belongs to another unit.
function appliedMode(unit: UnitView) {
  if (unit.heatDutyW != null && (unit.kind !== 'heater' || !Number.isFinite(unit.heatDutyW) ||
      unit.outletTemperatureK != null)) return
  if (!positiveOrNull(unit.outletTemperatureK) || !positiveOrNull(unit.outletPressurePa)) return
  if (unit.outletTemperatureK != null) return 'temperature'
  if (unit.kind === 'valve') return 'pressure'
  if (unit.kind === 'heater' && unit.heatDutyW != null) return 'duty'
  if (unit.kind === 'flash_drum' && unit.outletPressurePa != null) return 'adiabatic'
  return 'unspecified'
}

// A power-only change does not advance the document revision. Recheck the
// applied unit and all its ports before carrying pending text to a new token.
export function sameEquipment(old: UnitView | undefined, unit: UnitView | undefined) {
  return !!old && !!unit && old.kind === unit.kind && old.heatDutyW === unit.heatDutyW &&
    old.outletTemperatureK === unit.outletTemperatureK && old.outletPressurePa === unit.outletPressurePa &&
    old.ports.length === unit.ports.length && old.ports.every(before => unit.ports.some(after =>
      before.name === after.name && before.kind === after.kind && before.direction === after.direction &&
      before.streamId === after.streamId))
}

export function validEquipment(draft: DraftView, unit: UnitView) {
  const view = draft.equipment
  if (!['heater', 'valve', 'flash_drum'].includes(unit.kind) || draft.feed !== undefined ||
      typeof draft.canEdit !== 'boolean' || typeof draft.dirty !== 'boolean' ||
      typeof draft.canDutyEnter !== 'boolean') return false
  if (!draft.canEdit) return view === undefined && draft.submissionId === null && !draft.canDutyEnter
  if (!view || !shape(view, 'unitId', 'kind', 'mode', 'appliedMode', 'pressure', 'temperature',
    'duty', 'inletPressurePa', 'effectivePressurePa')) return false
  if (view.unitId !== draft.unitId || view.kind !== unit.kind || !modeFor(view.kind, view.mode) ||
      view.appliedMode !== appliedMode(unit) || !modeFor(view.kind, view.appliedMode) ||
      !positiveOrNull(view.inletPressurePa) || !positiveOrNull(view.effectivePressurePa) ||
      !cell(view.pressure, 'Pa') || (view.kind === 'valve' ? view.temperature !== null : !cell(view.temperature, 'K')) ||
      (view.kind !== 'heater' ? view.duty !== null : !cell(view.duty, 'W'))) return false
  if (draft.submissionId !== null && (!draft.submissionId || !draft.dirty ||
      view.pressure.error || view.duty?.error || view.temperature?.error)) return false
  return !draft.canDutyEnter || (!!draft.submissionId && view.mode === 'duty' && view.appliedMode === 'duty' &&
    view.duty?.dirty === true && !view.pressure.dirty)
}

export function equipmentRequest(action: Extract<Action, { command: 'edit_equipment' }>, drafts: DraftView[]) {
  if (!shape(action, 'command', 'payload') || !shape(action.payload, 'draftId', 'unitId', 'edit')) return
  const { draftId, unitId, edit } = action.payload
  const draft = drafts.find(d => d.draftId === draftId && d.unitId === unitId)
  if (draft?.equipment && allowsEquipment(draft.equipment, edit)) return draft
}

// Inactive values may be present for switching back. No input event is
// allowed to target such a value through the currently rendered review.
export function allowsEquipment(view: EquipmentDraftView, change: EquipmentEdit) {
  if (change?.kind === 'mode') return view.kind !== 'valve' && shape(change, 'kind', 'mode') && modeFor(view.kind, change.mode)
  if (change?.kind !== 'cell' || !shape(change, 'kind', 'target', 'edit')) return false
  const { target, edit } = change
  if (target === 'pressure') {
    if (view.kind === 'flash_drum' && view.mode === 'unspecified') return false
  } else if ((target !== 'duty' && target !== 'temperature') || view.mode !== target) return false
  const field = view[target]
  if (!field) return false
  switch (edit?.kind) {
    case 'replace': return shape(edit, 'kind', 'text') && typeof edit.text === 'string'
    case 'restore': return shape(edit, 'kind')
    case 'switch': return shape(edit, 'kind', 'unit') && field.units.includes(edit.unit)
    default: return false
  }
}
