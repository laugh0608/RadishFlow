import { useLayoutEffect, useRef, useState } from 'react'
import { current, send } from './connection'
import type { ObjectRef } from './diagramObjects'
import { Icon } from './Icon'
import { Modal } from './Modal'
import { LayoutNotice, ModelDifferences, ModelVersionPreview } from './ModelVersionPreview'
import { modelProtection, modelRows, modelVersionBlock, protectModel, workingComparison, type ModelHistory } from './modelHistory'
import type { CaseEntry, Frame, GraphView } from './protocol'
import { ContinueVersion, SaveVersion, type VersionMode } from './VersionDialog'
import { versionLabelIssue } from './versionHistory'

type Props = {
  frame: Frame
  mode: VersionMode
  graph: GraphView
  active: CaseEntry
  history: ModelHistory
  locate: (object: ObjectRef) => void
  close: () => void
}

export function ModelVersionDialog({ frame, mode, graph, active, history, locate, close }: Props) {
  const s = frame.snapshot
  const c = s.controls
  const { pending, error } = current()
  const { versionId, versions } = history
  const base = versions.find(v => v.snapshotId === history.baseSnapshotId)!
  const [selection, setSelection] = useState({ leftId: base.snapshotId, rightId: 'current' })
  const [working, setWorking] = useState(false)
  const pair = working ? workingComparison : selection
  const [confirming, setConfirming] = useState(false)
  const [submitted, setSubmitted] = useState<number>()
  const [consentId, setConsent] = useState<string | null>(null)
  const [requested, setRequested] = useState<typeof pair>()
  const [blocked, setBlocked] = useState(false)
  const back = useRef(false)
  const selected = versions.find(v => v.snapshotId === selection.leftId) ?? base
  const browsing = mode === 'history' && !confirming
  const rows = modelRows(history, pair)
  const comparing = !rows && !confirming && !s.package.candidate && !c.basis?.upgradeId && !c.topology?.preview
  const busy = submitted !== undefined && (!!pending || c.phase === 'saving')
  const failure = blocked ? '状态已改变，请返回重新核对。' : submitted !== undefined && !busy
    ? error || (s.issue && s.issue.message + ' · ' + s.issue.code) || undefined : undefined
  const warning = modelVersionBlock(s) || (mode === 'history' && !working && !selected.dependencyMatches
    ? '该版本所需的物性包版本或指纹与本机不符。可比较输入，暂不能从此版本继续。' : undefined)
  const protection = modelProtection(history)
  const protect = protectModel(s)
  const schema = c.basis!.schemaVersion
  const duplicate = history.currentMatch
  const upgrade = schema !== 7 && (mode === 'save' ? duplicate === null :
    confirming && protect && protection.some(row => !row.existing))
  const confirmed = upgrade && !!versionId && consentId === versionId
  const consent = upgrade && <label className="model-upgrade">
    <input type="checkbox" id="upgrade-model-version" checked={confirmed} disabled={busy || !versionId}
      onChange={e => setConsent(e.currentTarget.checked ? versionId : null)} />
    <span><b>确认将本机清单从 v{schema} 升级到 v7{confirming && ' 并保留差异'}</b>
      <small>先备份原清单、工程与已有布局，工程 v4 保持不变。旧版工作台可能无法再打开该案例。</small>
    </span>
  </label>

  // Ask the host for one pair at a time. A late response may only appear
  // under its own labels. Never silently retry a rejected comparison.
  useLayoutEffect(() => {
    if (!comparing || pending || c.phase !== 'idle' || s.close || requested === pair || submitted !== undefined) return
    setRequested(pair)
    send({ command: 'compare_model_versions', payload: pair })
  }, [pair, comparing, pending, c.phase, s.close, requested, submitted])
  useLayoutEffect(() => {
    if (mode === 'save' && submitted !== undefined && versions.length > submitted) close()
  }, [mode, submitted, versions.length, close])
  useLayoutEffect(() => {
    if (browsing && !s.close) {
      const selector = back.current ? '#continue-version' : '.version-tree [aria-pressed=true]'
      document.querySelector<HTMLButtonElement>(selector)?.focus()
      back.current = false
    }
  }, [browsing, s.close])

  function cancel() {
    if (busy) return
    if (!confirming) return close()
    setSubmitted(undefined)
    setBlocked(false)
    setConsent(null)
    setConfirming(false)
    back.current = true
  }
  const retry = comparing && !pending && c.phase === 'idle' && !s.close && (requested === pair || submitted !== undefined)
  const compareIssue = comparing && !busy && (retry ? error || '未收到所选版本的差异。' : '正在核对所选输入…')
  const retryButton = retry && <button onClick={() => {
    setRequested(undefined)
    setSubmitted(undefined)
    setBlocked(false)
  }}>重新核对</button>
  return <Modal titleId="versions-title" className={browsing ? 'versions browser' : 'versions'} cancel={cancel}>
    <div className="version-header">
      <h2 id="versions-title"><Icon name={mode === 'save' ? 'layers' : 'tree'} />
        {mode === 'save' ? '另存为新版本' : '版本历史'}</h2>
      <span className="grow version-name" dir="auto">{active.name}</span>
      {browsing && <><span className="version-tag">工作基线 V{base.number}</span>
        <button id="compare-model-work" onClick={() => {
          setRequested(undefined)
          setWorking(!working)
        }}>{working ? '返回 V' + selected.number + ' 预览' : '比较上次保存与当前输入'}</button>
        <button id="close-model-history" className="bare" aria-label="关闭版本历史" onClick={cancel}><Icon name="x" /></button></>}
    </div>
    {mode === 'save' ? <SaveVersion base={base.number} next={versions.length} consent={consent}
      replace={protection.length === 2 && !protection[0].existing}
      warning={warning || (duplicate !== null ? '当前输入与 V' + duplicate + ' 相同，无需重复建版。' : undefined)}
      validate={(name, note) => versionLabelIssue(name, note) || compareIssue ||
        (upgrade && !confirmed ? '请先确认清单升级。' : undefined)}
      busy={busy} failure={failure} cancel={cancel}
      save={(name, note) => {
        if (!versionId || !rows || pending || busy) return
        const sent = send({ command: 'freeze_model_version', payload: { versionId, name, note, confirmUpgrade: confirmed } })
        setBlocked(!sent)
        if (sent) setSubmitted(versions.length)
      }}>
      {retryButton}
      {rows && <div className="model-save-diff" role="region" aria-label="正式输入差异" tabIndex={0}>
        <ModelDifferences graph={graph} left={'V' + base.number} target="当前输入" rows={rows} />
      </div>}
      <small>一并保存依赖、来源复核状态与当前布局。计算结果和草稿不写入版本。</small>
    </SaveVersion>
      : confirming ? <ContinueVersion version={selected.number} protect={protect} rows={protection} busy={busy}
        warning={warning} failure={failure} cancel={cancel} needsConsent={upgrade && !confirmed} submit={choice => {
          if (!versionId || pending || busy) return
          const sent = send({ command: 'continue_model_version', payload: {
            versionId, snapshotId: selected.snapshotId, choice, confirmUpgrade: choice === 'keep' && confirmed,
          } })
          setBlocked(!sent)
          if (sent) setSubmitted(versions.length)
        }}>
        {c.layout?.dirty && <p className="version-warning">当前布局尚未保存。保留时会
          {history.currentMatch === null ? '随新版本保存布局' : '单独备份布局'}，放弃会丢失位置与视口修改。</p>}
        <p><LayoutNotice version={selected} />。{selected.inputs.packageId ?
          '切换后请重新确认该版本的物性包，检查进料来源和规格。' : '此版本未声明物性包，可继续建模。'}</p>
        {consent}
      </ContinueVersion>
        : <>
          <ModelVersionPreview history={history} graph={graph} selected={selected} rightId={pair.rightId} working={working}
            choose={(leftId, rightId) => setSelection({ leftId, rightId })} rows={rows} dirty={c.dirty}
            savedSha={c.savedSha256} locate={object => { close(); locate(object) }} />
          <div className="version-footer">
            <small className={warning || error ? 'grow version-warning' : 'grow'} role="status">
              {warning || compareIssue || '预览和比较不会更改当前工程。点击有定位图标的差异可回到画布。'}</small>
            {retryButton}
            {!working && <>
              <span>已选 V{selected.number}</span>
              <button id="continue-version" className="primary" disabled={!!pending || !!warning || !rows}
                onClick={() => setConfirming(true)}>从此版本继续…</button>
            </>}
          </div>
        </>}
  </Modal>
}
