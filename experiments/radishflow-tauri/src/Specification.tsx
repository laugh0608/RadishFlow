import { Icon } from './Icon'
import { useLayoutEffect, useRef, useState } from 'react'
import { draftComposition } from './draftComposition'
import { cancelPendingEnter, current, edit, send } from './connection'
import type { DraftView, FieldKey, PowerUnit, Snapshot } from './protocol'
import './specification.css'

const devices = [
  { field: 'heaterDuty', tag: 'E-101', name: '加热器', label: '热负荷' },
  { field: 'feedTemperature', tag: 'F-101', name: '进料', label: '进料温度' },
] as const

type Props = {
  snapshot: Snapshot
  status: ReturnType<typeof current>
  showResults: () => void
  selected: FieldKey
  select: (field: FieldKey | null) => void
}

function DraftInput({ draft, snapshot, status }: Pick<Props, 'snapshot' | 'status'> & { draft: DraftView }) {
  const { field, unit, diagnostic, draftId, submissionId } = draft
  const { pending, typing } = status
  const { graph, controls } = snapshot
  const input = useRef<HTMLInputElement>(null)
  const [preedit, setPreedit] = useState<string | null>(null)
  const duty = field === 'heaterDuty'
  const device = duty ? devices[0] : devices[1]
  const feed = graph?.streams.find(s => s.feed)?.feed
  const watts = graph?.units.find(u => u.id === 'u-heater')?.heatDutyW
  const applied = duty ? (watts == null ? '—' : watts / 1000 + ' kW') : (feed ? feed.temperatureK + ' K' : '—')
  const editable = controls.canEdit && draft.canEdit
  const [ime] = useState(() => draftComposition(
    setPreedit, text => edit(field, text), () => cancelPendingEnter(field),
  ))
  useLayoutEffect(() => () => ime.dispose(), [ime])
  useLayoutEffect(() => {
    if (!editable || snapshot.close) {
      ime.dispose()
      setPreedit(null)
    }
  }, [editable, snapshot.close, ime])
  const busy = pending || preedit !== null
  const unsent = typing?.field === field ? typing.text : null
  const changed = draft.dirty || unsent != null || preedit != null

  function switchUnit(next: PowerUnit) {
    input.current?.focus()
    if (next !== unit) send({ command: 'switch_unit', payload: { draftId, unit: next } })
  }

  return <section className="spec">
    <div className="row">
      <label htmlFor="spec-value">{device.label}</label>
      <small className={changed ? 'changed' : ''}>已应用 {applied}</small>
    </div>
    <div className="input-row">
      <input ref={input} id="spec-value" type="text" spellCheck={false} autoComplete="off"
        aria-invalid={!!diagnostic} aria-describedby="draft-help"
        readOnly={!editable || (!!pending && unsent === null)}
        value={preedit ?? unsent ?? draft.text}
        onChange={e => ime.input(e.currentTarget.value, (e.nativeEvent as InputEvent).isComposing)}
        onCompositionStart={e => ime.start(e.currentTarget.value)}
        onCompositionEnd={e => ime.end(e.currentTarget.value, e.data)}
        onBlur={ime.blur}
        onKeyUp={ime.keyUp}
        onKeyDown={e => {
          if (!ime.enter(e.nativeEvent) || !duty || !editable) return
          e.preventDefault()
          edit(field, e.currentTarget.value, true)
        }} />
      {duty ? <div className="unit-switch" role="group" aria-label="热负荷单位">
        {(['W', 'kW'] as const).map(u => <button key={u} aria-pressed={unit === u}
          disabled={!editable || busy} onClick={() => switchUnit(u)}>{u}</button>)}
      </div> : <b>{unit}</b>}
    </div>
    <div id="draft-help" className={diagnostic ? 'invalid' : ''}>
      {preedit !== null ? '正在组字，确认候选词后再应用规格。' : diagnostic ? diagnostic.message + ' · ' + diagnostic.code :
        duty ? '单改热负荷可按回车应用。' : '点击应用后更新进料条件。'}
    </div>
    <div className="row">
      <button id="discard-draft" disabled={busy || !draftId || !controls.canEdit || (!changed && draft.canEdit)}
        onClick={() => send({ command: 'discard_draft', payload: { draftId } })}>放弃草稿</button>
      <button id="apply" className="primary" disabled={busy || !editable || !submissionId}
        onClick={() => submissionId && send({ command: 'apply_draft', payload: { submissionId, intent: 'apply' } })}>
        应用规格
      </button>
    </div>
  </section>
}

function Readings({ snapshot, showResults }: Pick<Props, 'snapshot' | 'showResults'>) {
  const { graph, result, controls } = snapshot
  const streams = [...(graph?.streams ?? [])].sort((a, b) => a.tag.localeCompare(b.tag))
  return <section className="readings">
    <h3>流股读数 <span>{result ? '已应用规格' : '暂无当前结果'}</span>
      <button onClick={showResults}>查看结果</button>
    </h3>
    <table>
      <thead><tr><th>位号</th><th>温度 K</th><th>流量 mol/s</th></tr></thead>
      <tbody>{streams.map(s => {
        const reading = result?.readings.streams.find(r => r.id === s.id)
        return <tr key={s.id} data-stream={s.id}>
          <td>{s.tag}</td><td>{reading?.temperatureK.toFixed(2) ?? '—'}</td>
          <td>{reading?.totalMolarFlowMolS.toFixed(4) ?? '—'}</td>
        </tr>
      })}</tbody>
    </table>
    {!!controls.pendingDrafts && <small>保存仅写入已应用的规格。</small>}
  </section>
}

export function Specification({ snapshot, status, selected, select, showResults }: Props) {
  const draft = snapshot.drafts.find(d => d.field === selected)
  return <aside className="inspector" aria-label="设备规格">
    <h2><span className="unit-icon"><Icon name={selected === 'heaterDuty' ? 'heat' : 'lab'} /></span>
      {selected === 'heaterDuty' ? 'E-101' : 'F-101'} <small>设备规格</small></h2>
    <div className="devices">
      {devices.map(d => <button key={d.field} aria-pressed={selected === d.field}
        onClick={() => select(d.field)}>
        {d.tag} {d.name}{snapshot.drafts.some(v => v.field === d.field && v.dirty) && <i title="未应用" />}
      </button>)}
    </div>
    {draft && <DraftInput key={draft.field} draft={draft} snapshot={snapshot} status={status} />}
    <Readings snapshot={snapshot} showResults={showResults} />
  </aside>
}
