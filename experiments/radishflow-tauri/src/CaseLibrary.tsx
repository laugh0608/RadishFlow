import { useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent } from 'react'
import { baseline, nameIssue, openable, overview, recentCases, savedAt } from './caseReview'
import { send } from './connection'
import { draftComposition } from './draftComposition'
import { Icon } from './Icon'
import { Modal } from './Modal'
import type { CaseEntry, Controls, LibraryView } from './protocol'
import brand from './brand.svg'
import './caseLibrary.css'

type Props = {
  library: LibraryView
  controls: Controls
  pending: boolean
  closing: boolean
  message: string | null
}

function NewCase({ entries, busy, message, cancel, text, setText }: {
  text: string, setText: (name: string) => void
  entries: CaseEntry[], busy: boolean, message: string | null, cancel: () => void
}) {
  const [preedit, setPreedit] = useState<string | null>(null)
  const [sent, setSent] = useState(false)
  const [ime] = useState(() => draftComposition(setPreedit, setText, () => setSent(false)))
  const input = useRef<HTMLInputElement>(null)
  const issue = nameIssue(text, entries)
  const warning = preedit === null && (text && issue || sent && message)
  useLayoutEffect(() => () => ime.dispose(), [ime])
  useLayoutEffect(() => {
    if (!busy && sent && message) input.current?.select()
  }, [busy, sent, message])
  function submit() {
    if (busy || issue || preedit !== null) return
    setSent(true)
    send({ command: 'create_case', payload: { name: text.trim() } })
  }
  return <Modal titleId="create-title" cancel={() => { if (!busy) cancel() }}>
    <div className="new-case">
      <h2 id="create-title">新建案例</h2>
      <div className="template"><Icon name="lab" />四组分闪蒸 · PR76 合成模板</div>
      <label htmlFor="case-name">案例名称</label>
      <input id="case-name" ref={input} spellCheck={false} autoComplete="off"
        placeholder="例如，闪蒸进料温度对比" value={preedit ?? text} readOnly={busy}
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
      <p>创建时在本机保留初始版本 V0。之后按 ⌘ S 只更新工作副本。</p>
      <div className="row">
        <button disabled={busy} onClick={cancel}>取消</button>
        <button className="primary" id="create-case" disabled={busy || !!issue || preedit !== null} onClick={submit}>
          {busy ? '正在创建…' : '创建并打开'}
        </button>
      </div>
    </div>
  </Modal>
}

function CaseList({ entries, selected, select }: {
  entries: CaseEntry[], selected: CaseEntry, select: (id: string) => void
}) {
  function step(e: KeyboardEvent, index: number) {
    if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey || e.nativeEvent.isComposing || e.keyCode === 229) return
    const next = e.key === 'ArrowUp' ? index - 1 : e.key === 'ArrowDown' ? index + 1 :
      e.key === 'Home' ? 0 : e.key === 'End' ? entries.length - 1 : null
    if (next === null) return
    e.preventDefault()
    if (!entries[next]) return
    select(entries[next].caseId)
    e.currentTarget.parentElement?.querySelectorAll('button')[next]?.focus()
  }
  return <div className="case-list" role="group" aria-label="最近保存">
    {entries.map((entry, index) => {
      const current = entry === selected
      const summary = overview(entry)
      return <button className="case-item" key={entry.caseId} tabIndex={current ? 0 : -1}
        aria-pressed={current} aria-label={entry.name} title={entry.name}
        onClick={e => { select(entry.caseId); e.currentTarget.focus() }} onKeyDown={e => step(e, index)}>
        <Icon name="file" />
        <span className="grow"><b dir="auto">{entry.name}</b>
          <small>{savedAt(entry.savedAtMs)} · {entry.lastSavedWithVersion || '写入版本未知'}</small>
        </span>
        <span className={summary === '可打开' ? 'good' : 'warn'}>{summary}</span>
      </button>
    })}
  </div>
}

const checkLabel = { ok: '通过', blocked: '阻止', notice: '提示', unknown: '未核查' }

function CasePreview({ entry, disabled }: { entry: CaseEntry, disabled: boolean }) {
  const { caseId, previewId, checks } = entry
  const ready = openable(entry)
  const reason = checks.find(check => check.status === 'blocked')?.detail
  return <article className="case-preview" aria-labelledby="case-title">
    <div className="preview-head">
      <h2 id="case-title" dir="auto">{entry.name}</h2>
      <button id="open-case" className="primary" disabled={disabled || !ready}
        onClick={() => previewId && send({ command: 'open_case', payload: { caseId, previewId } })}>
        打开案例<Icon name="flow" />
      </button>
    </div>
    <div className="case-scroll" tabIndex={0} role="region" aria-label="案例信息和兼容预检">
      <dl>
        <dt>案例 ID</dt><dd className="case-id">{caseId}</dd>
        <dt>最近保存</dt><dd>{savedAt(entry.savedAtMs)}</dd>
        <dt>工作副本</dt><dd>{ready ? baseline(entry) : '未核实'}
          {ready && entry.versionCount !== undefined && '　/　共 ' + entry.versionCount + ' 个版本'}</dd>
        <dt>创建软件</dt><dd>{entry.softwareVersion || '未知'}</dd>
        <dt>写入软件</dt><dd>{entry.lastSavedWithVersion || '未知'}</dd>
      </dl>
      <h3>兼容预检<span>{checks.length} 项</span></h3>
      <ul>
        {checks.map(({ label, status, detail }, i) =>
          <li key={i} className={status}>
            <b>{label}</b><span>{detail}</span>
            <strong>{checkLabel[status]}</strong>
          </li>)}
      </ul>
    </div>
    <div className={'preview-note' + (ready ? '' : ' warn')}>
      <Icon name={ready ? 'lab' : 'warn'} />
      {ready ? '打开后先查阅输入。确认物性包和组分后，可手动恢复计算。' : reason || '暂时无法打开。请核对预检详情，处理后刷新列表。'}
    </div>
  </article>
}

function EmptyLibrary({ busy, failed }: { busy: boolean, failed: boolean }) {
  if (busy || failed) return <div className="empty-library" role="status">
    {busy ? '正在读取案例库…' : '未能读取案例库，请刷新列表重试。'}
  </div>
  return <div className="empty-library">
    <svg viewBox="0 0 300 118" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden="true">
      <path d="M12 60h212m0-41h62m-62 82h62M43 55l6 5-6 5m74-10 6 5-6 5m156-51 6 5-6 5m0 72 6 5-6 5" />
      <circle cx="82" cy="60" r="23" fill="white" />
      <path d="M59 60h11l6-11 12 22 6-11h11M140 48l40 24V48l-40 24z" />
      <rect x="203" y="10" width="42" height="98" rx="20" fill="white" />
      <path d="M204 65q10-6 20 0t20 0v23a20 20 0 0 1-40 0z" stroke="none" fill="#92deca" />
      <path d="M203 65q10-6 21 0t21 0" />
    </svg>
    <h2>还没有本机案例</h2>
    <p>新建案例，从四组分闪蒸模板开始。保存后可在这里继续工作。</p>
  </div>
}

export function CaseLibrary({ controls, library, pending, closing, message }: Props) {
  const [selection, select] = useState<string>()
  const [creating, setCreating] = useState(false)
  // Preserve the name if native Quit temporarily replaces the dialog.
  const [name, setName] = useState('')
  const root = useRef<HTMLElement>(null)
  const busy = pending || controls.phase !== 'idle' || closing
  const entries = useMemo(() => recentCases(library.entries), [library.entries])
  const entry = entries.find(item => item.caseId === selection) ?? entries[0]
  useLayoutEffect(() => {
    if (!busy && !creating && document.activeElement === document.body) {
      root.current?.querySelector<HTMLButtonElement>(entry ? '.case-item[aria-pressed=true]' : '#new-case')?.focus()
    }
  }, [busy, creating, entry])
  return <main className="case-library" ref={root} aria-busy={busy}>
    <div className="library-inner">
      <header className="library-brand">
        <img src={brand} alt="" /><span className="word">RadishFlow</span>
        <small>本机软件 · {library.softwareVersion}</small>
        <button id="open-saved" disabled={busy || !controls.canOpenSaved}
          title="选择 acyclic.rfproj.json，在独立副本中查阅，不加入案例库。"
          onClick={() => send({ command: 'open_saved_copy' })}>
          <Icon name="folder" />打开已保存副本…
        </button>
      </header>
      <div className="library-title">
        <h1>本机案例库</h1>
        <button id="refresh-cases" onClick={() => send({ command: 'list_cases' })} disabled={busy}>
          <Icon name="refresh" />刷新列表
        </button>
        <button className="primary" id="new-case" disabled={busy}
          onClick={e => { e.currentTarget.focus(); setCreating(true) }}>
          <Icon name="plus" />新建案例
        </button>
      </div>
      {message && !creating && <div role="alert">{message}</div>}
      {library.loaded && entry ? <div className="library-columns">
        <div className="recent-cases">
          <h3>最近保存<span>{busy ? '正在处理…' : entries.length + ' 个案例'}</span></h3>
          <CaseList entries={entries} selected={entry} select={select} />
        </div>
        <CasePreview key={entry.caseId} entry={entry} disabled={busy} />
      </div> : <EmptyLibrary busy={busy} failed={!library.loaded} />}
      {creating && !closing && <NewCase entries={entries} busy={busy} message={message}
        text={name} setText={setName} cancel={() => { setName(''); setCreating(false) }} />}
    </div>
  </main>
}
