import { Icon } from './Icon'
import { useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { draftComposition } from './draftComposition'
import { cancelPendingEnter, current, edit, send } from './connection'
import type { DraftView, PowerUnit, Snapshot } from './protocol'
import './specification.css'

type Props = {
  draft: DraftView
  snapshot: Snapshot
  status: ReturnType<typeof current>
  children: ReactNode
  activate: (index: number) => void
}

export function Specification({ draft, snapshot, status, children, activate }: Props) {
  const { field, unit, diagnostic, draftId, submissionId } = draft
  const { pending, typing } = status
  const { graph, controls } = snapshot
  const input = useRef<HTMLInputElement>(null)
  const [preedit, setPreedit] = useState<string | null>(null)
  const duty = field === 'heaterDuty'
  const label = duty ? '热负荷' : '进料温度'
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

  return <>
    <div className="card-scroll spec" tabIndex={0}>
      <div className="row">
        <label htmlFor="spec-value">{label}</label>
        <small className={changed ? 'changed' : ''}>已应用 {applied}</small>
      </div>
      <div className="input-row">
        <Icon name={duty ? 'heat' : 'lab'} />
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
            if (e.key === 'Escape' && !e.repeat && !e.nativeEvent.isComposing && e.keyCode !== 229 && !busy) {
              e.preventDefault()
              if (changed && editable) send({ command: 'discard_draft', payload: { draftId } })
              activate(0)
              return
            }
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
      {children}
    </div>
    <footer className="card-actions">
      <button className="link" onClick={() => activate(1)}>
        <Icon name="table" />设备结果</button>
      <span className="grow" />
      <button id="discard-draft" disabled={busy || !draftId || !controls.canEdit || (!changed && draft.canEdit)}
        onClick={() => send({ command: 'discard_draft', payload: { draftId } })}>放弃草稿</button>
      <button id="apply" className="primary" disabled={busy || !editable || !submissionId}
        onClick={() => submissionId && send({ command: 'apply_draft', payload: { submissionId, intent: 'apply' } })}>
        <Icon name="check" />应用规格
      </button>
    </footer>
  </>
}
