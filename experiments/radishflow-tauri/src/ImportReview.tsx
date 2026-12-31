import { useLayoutEffect, useState } from 'react'
import { importedCases } from './caseDelivery'
import { nameIssue } from './caseReview'
import { send } from './connection'
import { draftComposition } from './draftComposition'
import type { DeliveryReport, ImportPreview, LibraryView } from './protocol'

type Props = {
  library: LibraryView
  report: DeliveryReport
  plan: ImportPreview
  busy: boolean
  message: string | null
  locate: (caseId: string) => void
  dismiss: () => void
}

export function ImportReview({ library, report, plan, busy, message, locate, dismiss }: Props) {
  const local = importedCases(library, report, plan)
  const [selection, select] = useState(local?.[0]?.caseId)
  const [another, setAnother] = useState(false)
  const [name, setName] = useState(plan.suggestedName)
  const [preedit, setPreedit] = useState<string | null>(null)
  const [ime] = useState(() => draftComposition(setPreedit, setName, () => {}))
  useLayoutEffect(() => () => ime.dispose(), [ime])
  const current = local?.find(entry => entry.caseId === selection)
  const duplicate = !!local?.length
  const creating = !!local && (!duplicate || another)
  const issue = creating && nameIssue(name, library.entries)
  const blocked = busy || !local || (creating ? !!issue || preedit !== null : !current)
  function proceed() {
    if (blocked) return
    if (creating) send({ command: 'prepare_import', payload: {
      inspectionId: plan.inspectionId, name: name.trim(), another,
    } })
    else if (current) locate(current.caseId)
  }
  const hint = !local ? '本机列表与预检记录不一致，请关闭后刷新列表，再重新选择文件。' :
    creating ? '仅核对名称和来源，下一步确认后才创建独立案例。' : '定位后请核对本机案例的预检结果，再决定是否打开。'
  return <>
    {local && <div className="import-review">
      {duplicate && <>
        <label htmlFor="existing-import">同一交付件已导入 {local.length} 份</label>
        <select id="existing-import" disabled={busy || another} value={selection}
          onChange={event => select(event.currentTarget.value)}>
          {local.map(entry => <option key={entry.caseId} value={entry.caseId}>{entry.name}</option>)}
        </select>
        <label className="import-another">
          <input id="another-import" type="checkbox" checked={another} disabled={busy}
            onChange={event => setAnother(event.currentTarget.checked)} />
          仍要另建一份独立案例，保留已有副本
        </label>
      </>}
      {creating && <>
        <label htmlFor="import-name">新案例名称</label>
        <input id="import-name" value={preedit ?? name} readOnly={busy} autoComplete="off" spellCheck={false}
          aria-invalid={!!issue} aria-describedby="import-help"
          onChange={event => ime.input(event.currentTarget.value, (event.nativeEvent as InputEvent).isComposing)}
          onCompositionStart={event => ime.start(event.currentTarget.value)}
          onCompositionEnd={event => ime.end(event.currentTarget.value, event.data)}
          onBlur={ime.blur} onKeyUp={ime.keyUp}
          onKeyDown={event => {
            if (!ime.enter(event.nativeEvent)) return
            event.preventDefault()
            proceed()
          }} />
      </>}
    </div>}
    <div className="version-footer">
      <small className={'grow' + (message || issue || !local ? ' version-warning' : '')} role="status" id="import-help">
        {busy ? '正在处理…' : message || issue || hint}
      </small>
      <button id="dismiss-delivery" disabled={busy} onClick={dismiss}>{local ? '取消' : '关闭'}</button>
      {local && <button id={creating ? 'prepare-import' : 'locate-import'} className="primary" disabled={blocked}
        onClick={proceed}>{creating ? '核对导入…' : '定位已有案例'}</button>}
    </div>
  </>
}
