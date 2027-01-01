import { useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent } from 'react'
import { baseline, forkName, openable, overview, recentCases, reviewedVersionSource, savedAt } from './caseReview'
import { send } from './connection'
import { NewCase, type CaseStart } from './NewCase'
import { Icon } from './Icon'
import { CaseOriginDetails } from './CaseOriginDetails'
import { CaseChecks } from './CaseChecks'
import { DeliveryDialog } from './DeliveryDialog'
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

export function RecoveryNotice({ message }: { message: string }) {
  return <div className="case-recovery" role="status" aria-label="案例库恢复提示">
    <Icon name="warn" /><span>{message}</span>
  </div>
}

function CaseList({ entries, selected, select, disabled }: {
  entries: CaseEntry[], selected: CaseEntry, select: (id: string) => void, disabled: boolean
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
        data-authoring={entry.authoring}
        aria-pressed={current} aria-label={entry.name} title={entry.name} disabled={disabled}
        onClick={e => { select(entry.caseId); e.currentTarget.focus() }} onKeyDown={e => step(e, index)}>
        <Icon name="file" />
        <span className="grow"><b dir="auto">{entry.name}</b>
          <small>{entry.authoring && '建模 · '}{savedAt(entry.savedAtMs)} · {entry.lastSavedWithVersion || '写入版本未知'}</small>
        </span>
        <span className={summary === '可打开' ? 'good' : 'warn'}>{summary}</span>
      </button>
    })}
  </div>
}

function CasePreview({ entry, disabled, preview, startExport }: {
  entry: CaseEntry, disabled: boolean, preview: () => void, startExport: () => void
}) {
  const { caseId, previewId, checks } = entry
  const ready = openable(entry)
  const reason = checks.find(check => check.status === 'blocked')?.detail
  const guidance = entry.authoring ? '建模案例 · 打开后可在工程菜单查阅版本历史。重新确认物性包并通过预检后可恢复计算。暂不支持复刻和导出。'
    : '打开后先查阅输入。确认物性包和组分后，可手动恢复计算。'
  return <article className="case-preview" data-authoring={entry.authoring} aria-labelledby="case-title">
    <div className="preview-head">
      <h2 id="case-title" dir="auto">{entry.name}</h2>
      {!entry.authoring && <button id="preview-export" disabled={disabled || !ready} onClick={startExport}>
        <Icon name="save" />导出案例…
      </button>}
      {!entry.authoring && <button id="preview-fork" disabled={disabled || !ready} onClick={e => {
        e.currentTarget.focus()
        preview()
      }}><Icon name="layers" />复刻为新案例…</button>}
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
          {ready && entry.authoring && (entry.generation ? '　/　已更新 ' + entry.generation + ' 次' : '　/　初始保存')}
          {ready && entry.versionCount !== undefined && '　/　共 ' + entry.versionCount + ' 个版本'}</dd>
        <dt>创建软件</dt><dd>{entry.softwareVersion || '未知'}</dd>
        <dt>写入软件</dt><dd>{entry.lastSavedWithVersion || '未知'}</dd>
      </dl>
      <CaseOriginDetails entry={entry} />
      <CaseChecks checks={checks} />
    </div>
    <div className={'preview-note' + (ready ? '' : ' warn')}>
      <Icon name={ready ? 'lab' : 'warn'} />
      {ready ? guidance : reason || '暂时无法打开。请核对预检详情，处理后刷新列表。'}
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
    <p>新建空白案例、从四组分闪蒸示例开始，或导入单版本交付件。</p>
  </div>
}

type ForkRequest = { caseId: string, previewId: string, previous?: string, snapshotId?: string }

export function CaseLibrary({ controls, library, pending, closing, message }: Props) {
  const [selection, select] = useState<string>()
  const [creating, setCreating] = useState<CaseStart>()
  const [importing, setImporting] = useState(false)
  const [request, setRequest] = useState<ForkRequest>()
  const returnTo = useRef<string | null>(null)
  // Preserve the chosen start and name if Quit temporarily replaces the dialog.
  const [name, setName] = useState('')
  const root = useRef<HTMLElement>(null)
  const busy = pending || controls.phase !== 'idle' || closing
  const delivery = library.delivery
  const entries = useMemo(() => recentCases(library.entries), [library.entries])
  const entry = entries.find(item => item.caseId === selection) ?? entries[0]
  // A retained host preview must never open a dialog on reload or a failed retry.
  const preview = library.fork
  const fork = request && preview && preview.caseId === request.caseId &&
    preview.previewId === request.previewId && preview.forkId !== request.previous &&
    entry && reviewedVersionSource(library, preview) === entry ? preview : undefined
  function previewFork() {
    if (!entry?.previewId || busy) return
    const source = { caseId: entry.caseId, previewId: entry.previewId }
    setRequest({ ...source, previous: library.fork?.forkId })
    setName(forkName(entry.name, entries))
    returnTo.current = '#preview-fork'
    send({ command: 'preview_fork', payload: source })
  }
  function startExport() {
    if (busy || !entry?.previewId) return
    setRequest(undefined)
    returnTo.current = '#preview-export'
    send({ command: 'preview_export', payload: { caseId: entry.caseId, previewId: entry.previewId } })
  }
  function inspect(importCase: boolean) {
    if (busy || delivery) return
    setRequest(undefined)
    setImporting(importCase)
    returnTo.current = importCase ? '#import-case' : '#inspect-delivery'
    send({ command: importCase ? 'inspect_import' : 'inspect_delivery' })
  }
  function locate(id: string) {
    if (busy) return
    select(id)
    returnTo.current = '.case-item[aria-pressed=true]'
    send({ command: 'dismiss_delivery' })
  }
  useLayoutEffect(() => {
    if (busy || creating || fork || delivery) return
    if (returnTo.current) {
      root.current?.querySelector<HTMLButtonElement>(returnTo.current)?.focus()
      returnTo.current = null
    }
    if (document.activeElement === document.body) {
      root.current?.querySelector<HTMLButtonElement>(entry ? '.case-item[aria-pressed=true]' : '#new-case')?.focus()
    }
  }, [busy, creating, entry, fork, delivery])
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
        <button id="inspect-delivery" disabled={busy} title="只读检查 .rfcase.json，不创建案例或启动计算。"
          onClick={() => inspect(false)}>
          <Icon name="file" />预检交付件…
        </button>
        <button id="refresh-cases" onClick={() => send({ command: 'list_cases' })} disabled={busy}>
          <Icon name="refresh" />刷新列表
        </button>
        <button id="import-case" disabled={busy || !library.loaded}
          title={library.loaded ? '先预检 .rfcase.json，核对后再复刻为独立案例。' : '请先刷新案例列表。'}
          onClick={() => inspect(true)}>
          <Icon name="add" />导入案例…
        </button>
        <button className="primary" id="new-case" disabled={busy}
          onClick={e => { e.currentTarget.focus(); setRequest(undefined); setName(''); setCreating('example') }}>
          <Icon name="plus" />新建案例
        </button>
      </div>
      {message && !creating && !fork && !delivery && <div role="alert">{message}</div>}
      {library.recovery && <RecoveryNotice message={library.recovery} />}
      {library.loaded && entry ? <div className="library-columns">
        <div className="recent-cases">
          <h3>最近保存<span>{busy ? '正在处理…' : entries.length + ' 个案例'}</span></h3>
          <CaseList entries={entries} selected={entry} disabled={busy}
            select={id => { returnTo.current = null; setRequest(undefined); select(id) }} />
        </div>
        <CasePreview preview={previewFork} startExport={startExport} key={entry.caseId} entry={entry} disabled={busy} />
      </div> : <EmptyLibrary busy={busy} failed={!library.loaded} />}
      {(creating || fork) && !closing && <NewCase entries={entries} busy={busy} message={message}
        fork={request && fork && { preview: fork, source: entry, snapshotId: request.snapshotId,
          select: snapshotId => setRequest({ ...request, snapshotId }) }}
        start={creating} setStart={setCreating}
        text={name} setText={setName} cancel={() => { setName(''); setCreating(undefined); setRequest(undefined) }} />}
      {delivery && !closing && <DeliveryDialog library={library} delivery={delivery}
        controls={controls} busy={busy} message={message} locate={importing ? locate : undefined} />}
    </div>
  </main>
}
