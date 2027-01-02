import { useLayoutEffect, useRef, useState } from 'react'
import { nameIssue, savedAt } from './caseReview'
import { send } from './connection'
import { draftComposition } from './draftComposition'
import { Icon } from './Icon'
import { Modal } from './Modal'
import type { CaseEntry, CaseVersion, ForkPreview } from './protocol'
import { duty } from './versionHistory'
import { FeedInputs, VersionTree } from './VersionPreview'
import './versionHistory.css'

export type CaseStart = 'example' | 'blank'

type Fork = {
  source: CaseEntry
  preview: ForkPreview
  snapshotId?: string
  select: (snapshotId: string) => void
}

function ForkInputs({ fork, version }: { fork: Fork, version: CaseVersion }) {
  const { history } = fork.preview
  const data = version.inputs
  return <>
    <div className="fork-route">
      <b>V{version.number}</b><Icon name="flow" /><b>新案例 V0</b>
      <span className="grow version-name" dir="auto" title={version.name}>{version.name}</span>
    </div>
    <dl>
      <dt>建版时间</dt><dd>{savedAt(version.createdAtMs)}</dd>
      <dt>E-101 热负荷</dt><dd>{duty(data.heaterDutyW)}</dd>
      <FeedInputs inputs={data} />
      <dt>物性方法</dt><dd>PR76 · 四组分内置合成包 {history.packageVersion}</dd>
      <dt>物性包声明</dt><dd>{data.propertyPackageId ?? '未声明'}</dd>
      <dt>建版软件</dt><dd>{version.softwareVersion ?? '未知'}</dd>
      <dt>写入软件</dt><dd>{version.writtenWithVersion ?? '未知'}</dd>
    </dl>
    {(fork.source.differsFromBase ?? fork.source.differsFromV0) &&
      <div className="version-warning">工作副本与基线不同，未建版的改动不会带入新案例。</div>}
  </>
}

export function NewCase({ entries, busy, message, cancel, text, setText, fork, start, setStart }: {
  start?: CaseStart, setStart: (start: CaseStart) => void
  fork?: Fork
  text: string, setText: (name: string) => void
  entries: CaseEntry[], busy: boolean, message: string | null, cancel: () => void
}) {
  const history = fork?.preview.history
  const selected = history?.versions.find(v => v.snapshotId === (fork?.snapshotId ?? history.baseSnapshotId))
  const panel = useRef<HTMLDivElement>(null)
  const input = useRef<HTMLInputElement>(null)
  useLayoutEffect(() => {
    if (selected) {
      input.current?.closest('dialog')?.querySelector<HTMLButtonElement>('.version-tree [aria-pressed=true]')?.focus()
      panel.current?.scrollTo(0, 0)
    }
  }, [selected?.snapshotId])
  const [preedit, setPreedit] = useState<string | null>(null)
  const [sent, setSent] = useState(false)
  const [ime] = useState(() => draftComposition(setPreedit, setText, () => setSent(false)))
  const issue = nameIssue(text, entries)
  const warning = preedit === null && (text && issue || sent && message)
  useLayoutEffect(() => () => ime.dispose(), [ime])
  useLayoutEffect(() => {
    if (!busy && sent && message) {
      input.current?.focus()
      input.current?.select()
    }
  }, [busy, sent, message])
  const blocked = busy || !!issue || preedit !== null
  const blank = start === 'blank'
  function choose(next: CaseStart) {
    setSent(false)
    setStart(next)
  }
  function submit() {
    if (blocked) return
    setSent(true)
    if (fork) {
      if (selected) send({ command: 'fork_case', payload: {
        forkId: fork.preview.forkId, snapshotId: selected.snapshotId, name: text.trim(),
      } })
    } else if (start) send({ command: blank ? 'create_blank_case' : 'create_case', payload: { name: text.trim() } })
  }
  const name = <>
    <label htmlFor="case-name">{fork ? '新案例名称' : '案例名称'}</label>
    <input id="case-name" ref={input} spellCheck={false} autoComplete="off"
      placeholder={blank ? '例如，原料预处理流程' : '例如，闪蒸进料温度对比'} value={preedit ?? text} readOnly={busy}
      aria-invalid={!!issue && !!text} aria-describedby="case-name-help"
      onChange={e => {
        setSent(false)
        ime.input(e.currentTarget.value, (e.nativeEvent as InputEvent).isComposing)
      }}
      onCompositionStart={e => ime.start(e.currentTarget.value)}
      onCompositionEnd={e => ime.end(e.currentTarget.value, e.data)}
      onBlur={ime.blur}
      onKeyUp={ime.keyUp}
      onKeyDown={e => {
        if (!ime.enter(e.nativeEvent)) return
        e.preventDefault()
        submit()
      }} />
    <small id="case-name-help" role="status" className={warning ? 'warn' : ''}>
      {warning || '最多 60 个字符，不能包含斜线或反斜线。'}
    </small>
  </>
  function dismiss() {
    if (!busy) cancel()
  }
  if (fork) return <Modal titleId="fork-title" className="versions fork" cancel={dismiss}>
    <div className="version-header">
      <h2 id="fork-title"><Icon name="layers" />复刻为新案例</h2>
      <span className="version-name grow" title={fork.source.name} dir="auto">{fork.source.name}</span>
      <span className="version-tag">本机案例库</span>
    </div>
    {selected && history ? <div className="version-browser">
      <VersionTree history={history} selected={selected} disabled={busy} choose={v => {
        setSent(false)
        fork.select(v.snapshotId)
      }} />
      <div className="version-form" ref={panel} role="region" aria-label="复刻预览" tabIndex={0}>
        <ForkInputs fork={fork} version={selected} />
        {name}
        <p>只复制所选版本的输入，保留来源记录。新案例独立保存，不会改写原案例。打开后先查阅，确认物性包和组分后再手动恢复计算。</p>
      </div>
    </div> : <div role="alert">来源版本已变化，请取消并刷新列表。</div>}
    <div className="version-footer">
      <small className="grow">{selected && <>已选 V{selected.number} · 不带入其他版本和计算结果</>}</small>
      <button disabled={busy} onClick={dismiss}>取消</button>
      <button className="primary" id="fork-case" disabled={blocked || !selected} onClick={submit}>
        {busy ? '正在复刻…' : '复刻并打开'}
      </button>
    </div>
  </Modal>
  return <Modal titleId="create-title" cancel={dismiss}>
    <div className="new-case">
      <h2 id="create-title">新建案例</h2>
      {name}
      <div className="case-start" role="radiogroup" aria-label="案例起点" aria-describedby="start-guide">
        <label>
          <input id="start-example" type="radio" name="start" checked={!blank} disabled={busy}
            onChange={() => choose('example')} />
          <span>示例案例<small>四组分闪蒸 · PR76</small></span>
        </label>
        <label>
          <input id="start-blank" type="radio" name="start" checked={blank} disabled={busy}
            onChange={() => choose('blank')} />
          <span>空白案例<small>从零开始建模</small></span>
        </label>
      </div>
      <p id="start-guide" aria-live="polite">{blank
        ? '确认后将在本机首次保存空白 PR76 工程（v4），保留初始版本 V0 和工作副本。选齐内置四组分、连线并应用全部规格后自动计算。重开需重新确认物性包并手动恢复。'
        : '创建时在本机保留初始版本 V0。之后按 ⌘ S 只更新工作副本。'}</p>
      <div className="row">
        <button disabled={busy} onClick={dismiss}>取消</button>
        <button className="primary" id="create-case" disabled={blocked} onClick={submit}>
          {busy ? '正在创建…' : blank ? '创建并保存空白案例' : '创建并打开'}
        </button>
      </div>
    </div>
  </Modal>
}
