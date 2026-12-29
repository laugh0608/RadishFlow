import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from 'react'
import { createRoot } from 'react-dom/client'
import { connect, current, observeCommit, send, subscribe } from './connection'
import { ProcessDiagram } from './ProcessDiagram'
import type { CloseChoice, FieldKey, Frame, Snapshot } from './protocol'
import { phases, workbenchStatus } from './workbenchStatus'
import brand from './brand.svg'
import './studio.css'
import { StreamPanel, UnitPanel } from './StreamPanel'
import { StreamTable } from './StreamTable'
import { navigate, reconcile, type Action } from './streamNavigation'
import { Specification } from './Specification'

function PackagePanel({ snapshot, pending, confirmation }: {
  snapshot: Snapshot, pending?: boolean, confirmation: string
}) {
  const { graph, controls, package: { bound, candidate, candidateId } } = snapshot
  const info = candidate ?? bound
  const feed = graph?.streams.find(s => s.feed)?.feed
  return <aside>
    <h2>物性方法 <span className={candidate || !bound ? 'badge' : 'badge ready'}>
      {candidate ? '待确认' : bound ? '已绑定' : '待选择'}
    </span></h2>
    <section>
      <h3>Peng–Robinson <span>PR76</span></h3>
      {info ? <>
        <strong className="pkg">{info.packageId}</strong>
        <dl>
          <dt>版本</dt><dd>{info.version}</dd>
          <dt>来源</dt><dd>{info.source === 'local-bundled' ? '本地合成样例' : info.source}</dd>
          <dt>焓模型</dt><dd>{info.hasEnthalpy ? '已提供' : '未提供'}</dd>
        </dl>
        <details><summary>载荷指纹</summary><code>{info.fingerprint}</code></details>
      </> : <p>在工作副本目录内按住 ⌘，同时选择 <b>full-manifest.json</b> 和 <b>full-payload.json</b>。</p>}
      {controls.reviewingSaved && <p className="review-note">
        已创建独立工作副本，原文件保持不变。{bound && !candidate ? '物性包已确认。' : '请重新确认物性包。'}
        点击「恢复自动计算」才会复算。
      </p>}
      {candidateId && <button id="confirm" className="primary"
        disabled={pending || !controls.canSelectPackage}
        onClick={() => send({ command: 'confirm_package', payload: { candidateId } })}>
        {confirmation}
      </button>}
      <button id="select" className={info ? '' : 'primary'} disabled={pending || !controls.canSelectPackage}
        onClick={() => send({ command: 'select_package' })}>{info ? '重新选择物性包' : '选择物性包'}</button>
    </section>
    {graph && <section>
      <h3>进料组成 <span>摩尔分率</span></h3>
      <table><thead><tr><th>组分</th><th>ID 匹配</th><th>占比</th></tr></thead>
        <tbody>{graph.components.map(component => {
          const x = feed?.overallMoleFractions[component.id]
          return <tr key={component.id}>
            <td>{component.name}</td>
            <td className="match">{info ? (info.componentIds.includes(component.id) ? '已匹配' : '缺失') : '—'}</td>
            <td>{x == null ? '—' : (100 * x).toFixed(1) + '%'}</td>
          </tr>
        })}</tbody>
      </table>
    </section>}
  </aside>
}

function Departure({ snapshot }: { snapshot: Snapshot }) {
  const ref = useRef<HTMLDialogElement>(null)
  const close = snapshot.close!
  function choose(choice: CloseChoice) {
    send({ command: 'resolve_close', payload: { closeId: close.closeId, choice } })
  }
  useEffect(() => { ref.current?.showModal() }, [])
  return <dialog ref={ref} aria-labelledby="close-title" onCancel={e => { e.preventDefault(); choose('return') }}>
    <h2 id="close-title">{close.waiting ? '正在结束工作台会话' : '关闭工作台？'}</h2>
    <p>{close.waiting ? '等待任务结束和写入完成。' : snapshot.controls.dirty
      ? '工程有未保存的修改。' : '当前没有未保存的工程修改。'}
      {snapshot.controls.pendingDrafts > 0 && '尚有未应用的草稿，请返回处理或放弃。'}
    </p>
    <div className="row">
      <button id="return" onClick={() => choose('return')}>返回</button>
      <button id="discard" disabled={close.waiting} onClick={() => choose('discard')}>
        {snapshot.controls.dirty || snapshot.controls.pendingDrafts ? '放弃并关闭' : '关闭'}
      </button>
      {snapshot.controls.dirty && <button className="primary" disabled={!close.canSave}
        onClick={() => choose('save')}>保存并关闭</button>}
    </div>
  </dialog>
}

function App() {
  const status = useSyncExternalStore(subscribe, current)
  const { frame, error, disconnected } = status
  useLayoutEffect(() => {
    if (!frame) observeCommit(null, null)
  }, [frame])
  if (!frame) return <div className="connecting">
    <img src={brand} alt="" /> {error || '正在连接工作台…'}
    {disconnected && <button onClick={() => location.reload()}>重新连接</button>}
  </div>
  return <Workbench frame={frame} status={status} />
}

function Workbench({ frame, status }: { frame: Frame, status: ReturnType<typeof current> }) {
  const { pending, error } = status
  const [previous, setNav] = useState(() => reconcile(undefined, frame))
  const nav = reconcile(previous, frame)
  if (nav !== previous) setNav(nav)
  const { target, mode: table, focus } = nav
  const root = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => observeCommit(frame, root.current), [frame, table])
  const device = target?.kind === 'device' ? target.device : null
  const selected = device === 'heaterDuty' || device === 'feedTemperature' ? device : null
  const streamId = target?.kind === 'stream' ? target.id : null
  const go = (action: Action) => setNav(navigate(nav, frame, action))
  const select = (field: FieldKey | null) => go({ type: 'device', device: field })
  useLayoutEffect(() => {
    if (focus?.at === 'diagram') {
      document.querySelector<SVGElement>('[data-pfd-stream][aria-pressed=true]')?.focus({ preventScroll: true })
    } else if (focus?.at === 'unit') {
      document.querySelector<SVGElement>('[data-pfd-unit][aria-pressed=true]')?.focus({ preventScroll: true })
    } else if (focus?.at === 'card') document.getElementById('stream-card')?.focus()
    else if (focus?.at === 'opener') document.getElementById('show-streams')?.focus()
  }, [focus])
  const detail = useRef<HTMLButtonElement>(null)
  const undo = frame.snapshot.controls.historyId
  useEffect(() => {
    function shortcuts(e: KeyboardEvent) {
      if (frame.snapshot.close || e.isComposing || e.keyCode === 229 ||
          e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement ||
          (e.target instanceof HTMLElement && e.target.isContentEditable)) return
      if (e.key.toLowerCase() === 'r' && frame.snapshot.graph && !e.repeat &&
          !e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey) {
        e.preventDefault()
        go({ type: 'table', mode: table ?? 'bottom' })
      }
      if (e.key === 'Escape' && table) {
        e.preventDefault()
        go({ type: 'table', mode: table === 'expanded' ? 'bottom' : undefined })
      } else if (e.key === 'Escape' && target?.kind === 'stream' && target.details) {
        e.preventDefault()
        go({ type: 'diagram', id: target.id })
      } else if (e.key === 'Escape' && target) {
        e.preventDefault()
        select(null)
        detail.current?.focus()
      }
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'z' && !e.shiftKey && !e.altKey) {
        e.preventDefault()
        if (!pending && undo && !e.repeat) send({ command: 'undo', payload: { historyId: undo } })
      }
    }
    window.addEventListener('keydown', shortcuts)
    return () => window.removeEventListener('keydown', shortcuts)
  }, [frame, pending, nav, undo])
  const s = frame.snapshot
  const { graph, controls: c, result, issue } = s
  const { saveId, runId } = c
  const unit = graph?.units.find(u => u.id === device)
  const guidance = issue?.code === 'studio.pr76.basis_required'
  const message = error || (issue && !guidance && issue.message + ' · ' + issue.code)
  const targets = issue ? [...issue.unitIds, ...issue.streamIds, ...issue.componentIds] : []
  const { cancelling, confirmation, status: phase } = workbenchStatus(s)
  return <div ref={root} className="studio" data-view={frame.viewId} data-session={frame.sessionId}
    data-phase={c.phase} data-result={result?.resultId} data-dirty={String(c.dirty)}>
    <header>
      <div className="brand"><img src={brand} alt="" />RadishFlow</div>
      <div className="document">
        <div>四组分闪蒸 <small>{c.reviewingSaved ? '查阅中' : '样例副本'}</small></div>
        {c.copyName && <small className="copy-name">保存至 {c.copyName}</small>}
      </div>
      <div className="grow" />
      {c.pendingDrafts > 0 && <small className="badge">{c.pendingDrafts} 项草稿未应用</small>}
      <small>{c.dirty ? '有未保存修改' : c.savedSha256 && '已保存'}</small>
      <button id="open-saved" disabled={pending || !c.canOpenSaved}
        title="选择已保存的 acyclic.rfproj.json，在新工作副本中编辑，原文件保持不变"
        onClick={() => send({ command: 'open_saved_copy' })}>打开已保存副本…</button>
      <button id="save" disabled={pending || !saveId || !c.dirty}
        onClick={() => saveId && send({ command: 'save_copy', payload: { saveId } })}>
        <svg width="16" height="16" viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1.6">
          <path d="M3 2h11l4 4v12H2V2Z M6 2v6h7V2 M6 18v-6h8v6" />
        </svg>保存副本
      </button>
    </header>
    <div className="workspace">
      <main>
        <div className="toolbar">
          <h2>{table === 'expanded' ? '流程结果' : '流程图'}</h2>
          {graph && <small>{graph.units.length} 台设备　{graph.streams.length} 股物流</small>}
          <div className="grow" />
          <button id="show-streams" disabled={!graph} aria-pressed={!!table} title="打开流股表 (R)"
            onClick={() => go({ type: 'table', mode: table ? undefined : 'bottom' })}>流股表</button>
          <button id="details" ref={detail} disabled={!graph} aria-pressed={!!selected}
            onClick={() => select(selected ? null : 'heaterDuty')}>详细设置</button>
          <fieldset disabled={pending}>
            <button id="undo" disabled={!undo} onClick={() => undo && send({ command: 'undo', payload: { historyId: undo } })}>撤销</button>
            {runId && <button key={JSON.stringify([frame.viewId, frame.sessionId, runId])}
              id="cancel-run" onClick={() => send({ command: 'cancel_run', payload: { runId } })}>取消计算</button>}
            {cancelling && <button disabled>取消中…</button>}
            {!runId && c.canPause && <button onClick={() => send({ command: 'pause_auto' })}>暂停自动计算</button>}
            {c.canResume && <button id="resume-auto" onClick={() => send({ command: 'resume_auto' })}>恢复自动计算</button>}
            <button id="sync" aria-label="刷新工作台快照" title="刷新工作台快照"
              onClick={() => send({ command: 'get_snapshot' })}>
              <svg width="16" height="16" viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1.7">
                <path d="M17 8a7 7 0 1 0 0 5M17 3v5h-5" />
              </svg>
            </button>
          </fieldset>
        </div>
        {message && <div role="alert">{message}
          {!error && targets.length > 0 && <span> · {targets.join(' / ')}</span>}
          {!error && issue?.unitIds.includes('u-feed') &&
            <button onClick={() => {
              if (selected === 'feedTemperature') document.querySelector<HTMLInputElement>('#spec-value')?.select()
              else select('feedTemperature')
            }}>定位进料温度</button>}
        </div>}
        {nav.notice && <div className="nav-notice" role="status">{nav.notice}</div>}
        {graph ? <ProcessDiagram key={nav.scope} snapshot={s} expanded={table === 'expanded'}
          selected={selected} onSelect={select} activeStream={streamId}
          onStream={id => go({ type: 'diagram', id })}
          onStreamDetails={id => go({ type: 'details', id })}
          activeUnit={unit?.id} onUnit={device => go({ type: 'device', device })} /> :
          <div className="canvas">
            <button disabled={!c.canOpen} onClick={() => send({ command: 'open_sample_copy' })}>
              {c.canOpen ? '打开样例副本' : phases[c.phase]}</button>
          </div>}
        {graph && table && <StreamTable graph={graph} snapshot={s} nav={nav} go={go} />}
      </main>
      {streamId && graph ? <StreamPanel key={streamId} graph={graph} snapshot={s} nav={nav} go={go} />
        : unit && graph ? <UnitPanel graph={graph} snapshot={s} unit={unit} go={go} />
        : selected && graph
        ? <Specification snapshot={s} status={status} selected={selected} select={select}
          showResults={() => go({ type: 'table', mode: table ?? 'bottom' })} />
        : <PackagePanel key={nav.scope} snapshot={s} pending={pending} confirmation={confirmation} />}
    </div>
    <footer role="status">
      <i />已连接　 ·　 本地 Rust 会话 <div className="grow" />
      {graph && <span>修订 {graph.revision}</span>}<b title={issue?.code}>{phase}</b>
    </footer>
    {s.close && <Departure snapshot={s} />}
  </div>
}

createRoot(document.getElementById('root')!).render(<App />)
connect()
