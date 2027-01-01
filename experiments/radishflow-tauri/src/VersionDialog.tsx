import { useLayoutEffect, useRef, useState } from 'react'
import { exportIssue } from './caseDelivery'
import { current, send } from './connection'
import { DeliveryDialog } from './DeliveryDialog'
import { draftComposition } from './draftComposition'
import { Icon } from './Icon'
import { Modal } from './Modal'
import type { CaseEntry, CaseVersion, ContinueChoice, Frame, GraphView, HistoryView } from './protocol'
import { protectWork, protectionPreview, versionBlock, versionIssue } from './versionHistory'
import { Differences, VersionPreview } from './VersionPreview'
import './versionHistory.css'

export type VersionMode = 'save' | 'history'
type Props = {
  mode: VersionMode
  frame: Frame
  active: CaseEntry
  graph: GraphView
  history: HistoryView
  close: () => void
}

function SaveVersion({ history, base, busy, warning, failure, save, cancel }: {
  history: HistoryView, base: CaseVersion, busy: boolean, warning?: string, failure?: string,
  save: (name: string, note: string) => void, cancel: () => void
}) {
  const [name, setName] = useState('')
  const [note, setNote] = useState('')
  const [preedit, setPreedit] = useState<string | null>(null)
  const [ime] = useState(() => draftComposition(setPreedit, setName, () => {}))
  useLayoutEffect(() => () => ime.dispose(), [ime])
  const issue = warning || versionIssue(history, name, note)
  const blocked = busy || !!issue || preedit !== null
  const next = history.versions.at(-1)!.number + 1
  const saved = protectionPreview(history)
  const replace = saved.length === 2 && !saved[0].existing
  function submit() {
    if (!blocked) save(name.trim(), note.trim())
  }
  return <>
    <div className="version-form">
      <div className="row"><span className="version-tag">父版本 V{base.number}</span>
        <Icon name="flow" /><b>新版本 V{next}</b>
        <small>保存当前正式输入，并将工作基线移至 V{next}。</small>
      </div>
      <Differences left={base} right={history.current} target="当前输入" />
      {replace && <div className="version-warning">上次保存的输入尚未建版，保存后会被当前输入替换。</div>}
      <label htmlFor="version-name">版本名称 <small>可选 · 最多 60 个字符</small></label>
      <input id="version-name" autoComplete="off" spellCheck={false} placeholder="例如，低负荷工况"
        aria-label="版本名称" value={preedit ?? name} readOnly={busy}
        onChange={e => ime.input(e.currentTarget.value, (e.nativeEvent as InputEvent).isComposing)}
        onCompositionStart={e => ime.start(e.currentTarget.value)}
        onCompositionEnd={e => ime.end(e.currentTarget.value, e.data)}
        onBlur={ime.blur} onKeyUp={ime.keyUp}
        onKeyDown={e => {
          if (!ime.enter(e.nativeEvent)) return
          e.preventDefault()
          submit()
        }} />
      <label htmlFor="version-note">版本说明 <small>可选 · 最多 300 个字符</small></label>
      <textarea id="version-note" rows={2} aria-label="版本说明" placeholder="记录改动与原因"
        value={note} readOnly={busy} onChange={e => setNote(e.currentTarget.value)} />
    </div>
    <div className="version-footer">
      <small className="grow version-warning" role="status">{issue || failure}</small>
      <button disabled={busy} onClick={cancel}>取消</button>
      <button id="confirm-version" className="primary" disabled={blocked} onClick={submit}>
        <Icon name="save" />{busy ? '正在保存…' : '保存新版本'}</button>
    </div>
  </>
}

function ContinueVersion({ history, version, protect, busy, warning, failure, submit, cancel }: {
  history: HistoryView, version: CaseVersion, protect: boolean, busy: boolean, warning?: string, failure?: string,
  submit: (choice: ContinueChoice) => void, cancel: () => void
}) {
  const first = useRef<HTMLButtonElement>(null)
  useLayoutEffect(() => first.current?.focus(), [failure])
  const rows = protectionPreview(history)
  const changes = rows.filter(row => !row.existing)
  const blocked = busy || !!warning
  return <>
    <div className="version-form">
      <h3>从 V{version.number} 继续工作？</h3>
      <p>将用 V{version.number} 的输入替换工作副本。已有版本全部保留，下次建版将以 V{version.number} 为父版本。
        当前结果与撤销记录会清空，进入查阅后需手动恢复计算。</p>
      {protect && <>
        <h3>切换前的工作 <span>默认保留</span></h3>
        {rows.map(row => <div className="version-kept" key={row.label}>
          {row.label}<b>{row.existing ? '已有相同版本' : '将保存为'} V{row.number}</b>
        </div>)}
        <small className="version-warning">{changes.length
          ? '选择放弃将丢失' + changes.map(row => row.label).join('和') + '中未建版的改动。'
          : '输入已有对应版本，无需重复建版。'}</small>
      </>}
      {(warning || failure) && <div className="version-warning" role="alert">{warning || failure}</div>}
    </div>
    <div className="version-footer">
      <button id="cancel-continue" disabled={busy} onClick={cancel}>取消</button>
      <span className="grow" />
      {protect && <button id="discard-continue" className="version-warning" disabled={blocked}
        onClick={() => submit('discard')}>放弃并继续</button>}
      <button id="confirm-continue" className="primary" ref={first} disabled={blocked}
        onClick={() => submit(protect ? 'keep' : 'continue')}>
        {busy ? '正在切换…' : protect ? '保留并继续' : '确认继续'}</button>
    </div>
  </>
}

export function VersionDialog({ mode, frame, active, graph, history, close }: Props) {
  const base = history.versions.find(v => v.snapshotId === history.baseSnapshotId)!
  const [selectedId, setSelectedId] = useState(base.snapshotId)
  const [comparisonId, setComparisonId] = useState<string>()
  const selected = history.versions.find(v => v.snapshotId === selectedId) ?? base
  const [confirming, setConfirming] = useState(false)
  const [submitted, setSubmitted] = useState<number>()
  const back = useRef(false)
  const { pending, error } = current()
  const { controls, issue, library } = frame.snapshot
  const [exportRequested, setExportRequested] = useState(false)
  const delivery = library?.delivery
  const exportBusy = !!pending || controls.phase !== 'idle' || !!frame.snapshot.close
  const busy = submitted !== undefined && (!!pending || controls.phase === 'saving')
  const failure = submitted !== undefined && !busy
    ? error || (issue ? issue.message + ' · ' + issue.code : undefined) : undefined
  const warning = versionBlock(frame.snapshot)
  const saveId = controls.saveId
  const browsing = mode === 'history' && !confirming
  useLayoutEffect(() => {
    // Continuing rotates the session and unmounts this dialog. A new version
    // is acknowledged in the existing session, after the save has completed.
    if (mode === 'save' && submitted !== undefined && history.versions.length > submitted) close()
  }, [mode, submitted, history.versions.length, close])
  useLayoutEffect(() => {
    if (browsing && !delivery && !frame.snapshot.close && !(exportRequested && exportBusy)) {
      const selector = back.current ? '#continue-version' :
        exportRequested ? '#preview-export' : '.version-tree [aria-pressed=true]'
      document.querySelector<HTMLButtonElement>(selector)?.focus()
      back.current = false
    }
  }, [browsing, exportRequested, exportBusy, delivery, frame.snapshot.close])
  if (library && delivery && !frame.snapshot.close) {
    return <DeliveryDialog library={library} delivery={delivery} initialId={selected.snapshotId}
      controls={controls} busy={exportBusy} message={error ?? null} />
  }
  const startingExport = exportRequested && exportBusy
  const incompatible = exportIssue(selected)
  const notice = (exportRequested && error) || (startingExport ? '正在准备导出…' : warning || incompatible)
  function cancel() {
    if (busy || startingExport) return
    if (!confirming) return close()
    back.current = true
    setSubmitted(undefined)
    setConfirming(false)
  }
  return <Modal titleId="versions-title" className={browsing ? 'versions browser' : 'versions'} cancel={cancel}>
    <div className="version-header">
      <h2 id="versions-title"><Icon name={mode === 'save' ? 'layers' : 'tree'} />
        {mode === 'save' ? '另存为新版本' : '版本历史'}</h2>
      <span className="grow version-name" dir="auto">{active.name}</span>
      {browsing && <><span className="version-tag">工作基线 V{base.number}</span>
        <button className="bare" aria-label="关闭版本历史" disabled={startingExport} onClick={cancel}><Icon name="x" /></button></>}
    </div>
    {mode === 'save' ? <SaveVersion history={history} base={base} busy={busy} warning={warning} failure={failure}
      save={(name, note) => {
        if (!saveId || pending) return
        setSubmitted(history.versions.length)
        send({ command: 'save_version', payload: { saveId, name, note } })
      }} cancel={cancel} />
      : confirming ? <ContinueVersion history={history} version={selected} protect={!!protectWork(frame.snapshot)}
        busy={busy} warning={warning} failure={failure} cancel={cancel} submit={choice => {
          if (!saveId || busy || pending || warning) return
          setSubmitted(history.versions.length)
          send({ command: 'continue_version', payload: { saveId, snapshotId: selected.snapshotId, choice } })
        }} />
        : <>
          <VersionPreview active={active} graph={graph} history={history} selected={selected} dirty={controls.dirty}
            choose={version => { if (!startingExport) setSelectedId(version.snapshotId) }}
            comparisonId={comparisonId} setComparisonId={setComparisonId} />
          <div className="version-footer">
            <small className={notice ? 'grow version-warning' : 'grow'} role="status">
              {notice || '预览与对比不会修改工作副本。'}</small>
            <span>已选 V{selected.number}</span>
            <button id="preview-export" title={incompatible} disabled={exportBusy || !active.previewId || !!incompatible}
              onClick={() => {
                if (!active.previewId || incompatible) return
                setExportRequested(true)
                send({ command: 'preview_export', payload: { caseId: active.caseId, previewId: active.previewId } })
              }}><Icon name="save" />导出案例…</button>
            <button id="continue-version" disabled={!!pending || !!warning} className="primary"
              onClick={() => setConfirming(true)}>从此版本继续…</button>
          </div>
        </>}
  </Modal>
}
