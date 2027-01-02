import { useState } from 'react'
import { basisLocked } from './basisProtocol'
import {
  editEquipment, modeEquipment, pendingEquipmentText, pendingInput, send, type current,
} from './connection'
import { Icon } from './Icon'
import { HeaterEntry } from './HeaterTask'
import type { Wiring } from './ModelTopology'
import type { DraftView, EquipmentDraftView, EquipmentMode, EquipmentTarget, Snapshot } from './protocol'
import { SpecificationInput, Units, type NumericField, type Preedit } from './SpecificationInput'
import './equipmentSpecification.css'

type Props = {
  draft: DraftView
  equipment: EquipmentDraftView
  snapshot: Snapshot
  status: ReturnType<typeof current>
  activate: (index: number) => void
  wire?: Wiring
}

const modes: Record<EquipmentDraftView['kind'], EquipmentMode[]> = {
  heater: ['unspecified', 'duty', 'temperature'],
  flash_drum: ['unspecified', 'adiabatic', 'temperature'],
  valve: [],
}

function modeLabel(kind: EquipmentDraftView['kind'], mode: EquipmentMode) {
  switch (mode) {
    case 'temperature': return kind === 'heater' ? '出口温度' : '定温定压'
    case 'duty': return '热负荷'
    case 'adiabatic': return '绝热定压'
    case 'unspecified': return '未指定'
    case 'pressure': return '出口绝压'
  }
}

function activeFields(equipment: EquipmentDraftView) {
  const fields: NumericField[] = []
  function add(target: EquipmentTarget, label: string) {
    const cell = equipment[target]
    if (cell) fields.push({ id: 'equipment-' + target, target, label, cell })
  }
  const flash = equipment.kind === 'flash_drum'
  if (equipment.mode === 'duty') add('duty', '热负荷')
  if (equipment.mode === 'temperature') add('temperature', flash ? '闪蒸温度' : '出口温度')
  if (!flash || equipment.mode !== 'unspecified') add('pressure', flash ? '闪蒸绝压' : '出口绝压')
  return fields
}

function appliedModeText(equipment: EquipmentDraftView) {
  const { appliedMode, kind, pressure } = equipment
  const values = [appliedMode === 'duty' ? equipment.duty :
    appliedMode === 'temperature' ? equipment.temperature : null]
  if (kind === 'flash_drum' && equipment.mode === 'unspecified') values.push(pressure)
  const parts = values.flatMap(cell => cell?.applied ? [cell.applied + ' ' + cell.unit] : [])
  return [modeLabel(kind, appliedMode), ...parts].join(' · ')
}

function PressureSummary({ equipment, editing }: { equipment: EquipmentDraftView, editing: boolean }) {
  const { pressure, inletPressurePa, effectivePressurePa } = equipment
  const effective = editing ? '核对中…' : pressure.error ? '待修正' :
    effectivePressurePa == null ? '待确认' : effectivePressurePa + ' Pa'
  return <div className="equipment-pressure">
    <dl>
      <dt>入口绝压</dt><dd>{inletPressurePa == null ? '待确认' : inletPressurePa + ' Pa'}</dd>
      <dt>有效出口绝压</dt><dd id="effective-pressure">{effective}</dd>
    </dl>
    <small>{editing ? '正在核对出口压力。' : !pressure.text ? '留空时沿用入口压力，无压降。' :
      inletPressurePa == null ? '入口压力确定后再核对出口压力。' : '出口压力不得高于入口压力。'}</small>
  </div>
}

export function EquipmentSpecification({ draft, equipment, snapshot, status, activate, wire }: Props) {
  const { kind, unitId, mode, appliedMode, pressure } = equipment
  const { draftId, submissionId, diagnostic } = draft
  const [preedit, setPreedit] = useState<Preedit>(null)
  const pending = pendingInput(status, draft)?.equipment?.[0]?.edit
  const editable = draft.canEdit && snapshot.controls.canEdit && !snapshot.close && !snapshot.library?.delivery &&
    !snapshot.controls.topology?.preview && !basisLocked(snapshot)
  const readOnly = !editable || (!!status.pending && (!pending || pending.kind === 'switch'))
  const locked = !editable || !!status.pending || !!preedit
  const fields = activeFields(equipment)
  const invalid = fields.some(field => field.cell.error)
  const flash = kind === 'flash_drum'
  const enteringDuty = pendingEquipmentText(status, draft, 'duty') !== undefined
  const editingPressure = preedit?.id === 'equipment-pressure' || pendingEquipmentText(status, draft, 'pressure') !== undefined
  const dutyOnly = mode === 'duty' && appliedMode === 'duty' && !pressure.dirty && !editingPressure
  const message = !pending && !invalid && diagnostic
  const statusLabel = pending || preedit ? '编辑中' : draft.dirty ? '草稿未应用' :
    invalid ? '待修正' : mode === 'unspecified' ? '待补全' :
      !flash && equipment.inletPressurePa == null ? '入口压力待确认' : '已应用'
  return <>
    <div className="card-scroll spec spec-fields equipment-spec" tabIndex={0}
      data-mode={mode} data-applied-mode={appliedMode} data-unit-id={unitId}>
      <h3>{flash ? '闪蒸方式' : kind === 'heater' ? '热规格' : '节流规格'}
        <span className={draft.dirty || invalid ? 'changed' : ''}>{statusLabel}</span>
      </h3>
      {kind !== 'valve' && <div role="group" aria-label="规格模式" className="equipment-modes">
        {modes[kind].map(option => <button key={option} disabled={locked} aria-pressed={mode === option}
          data-equipment-mode={option} onClick={() => mode !== option && modeEquipment(draft, option)}>
          {modeLabel(kind, option)}
        </button>)}
      </div>}
      {mode !== appliedMode && <small className="changed">原规格 · {appliedModeText(equipment)}</small>}
      {kind === 'heater' && <HeaterEntry snapshot={snapshot} unitId={unitId} />}
      {mode === 'unspecified' && <small className="equipment-note">
        {flash ? appliedMode === mode ? '请选择闪蒸方式并填写压力。' : '应用后将清空闪蒸温度和压力。' :
          appliedMode === mode ? '请选择热负荷或出口温度。' : '应用后将清空热规格，出口压力单独保留。'}
      </small>}
      {fields.map(field => {
        const { id, cell, target, label } = field
        const optional = target === 'pressure' && !flash
        return <div key={id} className="equipment-field">
          <label htmlFor={id}>{label}</label>
          <SpecificationInput {...{ draft, field, status, activate, readOnly, preedit, setPreedit }}
            placeholder={optional ? '沿用入口' : '必填'} dutyEnter={dutyOnly && (draft.canDutyEnter || enteringDuty)} />
          <Units draft={draft} field={field} disabled={locked} />
          {cell.dirty && <small className="changed">
            {cell.applied ? '已应用 ' + cell.applied + ' ' + cell.unit : optional ? '原先沿用入口' : '原值为空'}
          </small>}
        </div>
      })}
      {!flash && <>
        <button className="link" id="inherit-pressure" disabled={locked || !pressure.text}
          onClick={() => editEquipment(draft, 'pressure', '')}>清空并沿用入口压力</button>
        <PressureSummary equipment={equipment} editing={editingPressure} />
      </>}
      <div id="draft-help" className={message ? 'invalid' : ''} aria-live="polite">
        {preedit ? '正在组字，确认候选词后再应用规格。' : message ? message.message + ' · ' + message.code :
          dutyOnly ? '仅改热负荷时可按回车应用。Esc 还原当前项。' :
            fields.length > 1 ? 'Enter 切换到下一项，Esc 还原当前项。' : fields.length ? 'Esc 还原当前项。' : null}
        {draft.dirty && <div>保存仅写入已应用的规格。</div>}
      </div>
    </div>
    <footer className="card-actions">
      {wire && <button className="wire-danger" disabled={locked || !wire.enabled || wire.busy || draft.dirty}
        onClick={() => wire.remove('unit', unitId)}>删除设备…</button>}
      <span className="grow" />
      <button id="discard-draft" disabled={locked || !draft.dirty}
        onClick={() => send({ command: 'discard_draft', payload: { draftId } })}>放弃草稿</button>
      <button id="apply" className="primary" disabled={locked || invalid || !submissionId}
        onClick={() => submissionId && send({ command: 'apply_draft', payload: { submissionId, intent: 'apply' } })}>
        <Icon name="check" />应用规格
      </button>
    </footer>
  </>
}
