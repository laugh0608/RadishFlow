import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from 'react'
import { createRoot } from 'react-dom/client'
import { connect, current, observeCommit, requestSave, send, subscribe } from './connection'
import { ProcessDiagram } from './ProcessDiagram'
import { feedOutletOwner, feedSource, materialPorts, pressureFeed } from './materialPorts'
import { sampleDrawing, unitLabel, type ObjectRef } from './diagramObjects'
import type { CloseChoice, Frame, Snapshot } from './protocol'
import type { CheckIssue } from './preflightProtocol'
import { focusCheck } from './ModelPreflight'
import { phases, unsaved } from './workbenchStatus'
import { initialNavigation, placedUnit, primaryAction, type Menu, type Tray } from './workbenchLayout'
import { WorkbenchBars } from './WorkbenchBars'
import type { Selection } from './componentSelection'
import { TrayPanel } from './TrayPanel'
import { Icon } from './Icon'
import brand from './brand.svg'
import './studio.css'
import { StreamPanel } from './StreamPanel'
import { UnitPanel } from './UnitPanel'
import { StreamTable } from './StreamTable'
import { cardOpen, navigate, reading, reconcile, type Action } from './streamNavigation'
import { ObjectCard } from './ObjectCard'
import { restorePanelFocus } from './workbenchKeys'
import { CaseLibrary, RecoveryNotice } from './CaseLibrary'
import { CaseUpgrade } from './ModelBasis'
import { Modal } from './Modal'
import { HeaterTask } from './HeaterTask'
import { TopologyPanel, TopologyReview, useTopology } from './ModelTopology'

function Departure({ snapshot, queuedView }: { snapshot: Snapshot, queuedView?: boolean }) {
  const close = snapshot.close!
  const changes = unsaved(snapshot.controls, queuedView)
  function choose(choice: CloseChoice) {
    send({ command: 'resolve_close', payload: { closeId: close.closeId, choice } })
  }
  return <Modal titleId="close-title" cancel={() => choose('return')}>
    <h2 id="close-title">{close.returnToLibrary
      ? close.waiting ? '正在关闭案例' : '关闭案例并返回案例库？'
      : close.waiting ? '正在结束工作台会话' : '关闭工作台？'}</h2>
    <p>{close.waiting ? '等待任务结束和写入完成。' : changes
      ? changes + '。' : '当前没有未保存的修改。'}
      {queuedView && '视口调整尚未完成。请先返回再保存，或放弃并关闭。'}
      {snapshot.controls.pendingDrafts > 0 && '尚有未应用的草稿，请返回处理或放弃。'}
    </p>
    <div className="row">
      <button id="return" onClick={() => choose('return')}>返回</button>
      <button id="discard" disabled={close.waiting} onClick={() => choose('discard')}>
        {changes || snapshot.controls.pendingDrafts ? '放弃并关闭' : '关闭'}
      </button>
      {changes && <button className="primary" disabled={!close.canSave || queuedView}
        onClick={() => choose('save')}>保存并关闭</button>}
    </div>
  </Modal>
}

function App() {
  const status = useSyncExternalStore(subscribe, current)
  const { frame, error, disconnected } = status
  useLayoutEffect(() => {
    if (!frame) observeCommit(null, null)
    else if (frame.snapshot.library && !frame.snapshot.graph) observeCommit(frame, null)
  }, [frame])
  if (!frame) return <div className="connecting">
    <img src={brand} alt="" /> {error || '正在连接工作台…'}
    {disconnected && <button onClick={() => location.reload()}>重新连接</button>}
  </div>
  const { library, graph, controls, close, issue } = frame.snapshot
  if (library && !graph) return <>
    <CaseLibrary library={library} controls={controls} pending={!!status.pending} closing={!!close}
      message={error || (issue && issue.message + ' · ' + issue.code)} />
    {close && <Departure snapshot={frame.snapshot} />}
  </>
  return <Workbench frame={frame} status={status} />
}

function Workbench({ frame, status }: { frame: Frame, status: ReturnType<typeof current> }) {
  const { pending, error } = status
  const s = frame.snapshot
  const { graph, controls: c, result, issue } = s
  const design = c.vaporDesign ?? c.heaterDesign
  const [previous, setNav] = useState(() => initialNavigation(frame, innerWidth, innerHeight))
  const [menu, setMenu] = useState<Menu>()
  const [tray, setTray] = useState<Tray>()
  const [variables, setVariables] = useState(false)
  const [filter, setFilter] = useState('')
  const [selection, setSelection] = useState<Selection>()
  const trayOwner = useRef('')
  const commandOwner = useRef<EventTarget | null>(null)
  const focusOwner = useRef<Element | null>(null)
  const [addRequest, setAddRequest] = useState(0)
  const [pan, setPan] = useState(false)
  const [plain, setPlain] = useState(false)
  const [focused, setFocused] = useState(false)
  const nav = reconcile(previous, frame)
  if (nav.scope !== previous.scope) {
    setNav({ ...initialNavigation(frame, innerWidth, innerHeight), notice: nav.notice })
    setMenu(undefined)
    setTray(undefined)
    setFilter('')
    setAddRequest(0)
    setPan(false)
    setFocused(false)
  } else if (nav !== previous) setNav(nav)

  const { target, mode: table, focus } = nav
  const root = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => observeCommit(frame, root.current), [frame, table])
  useLayoutEffect(() => {
    if (s.library && graph && !s.close && document.activeElement === document.body) {
      document.getElementById('project')?.focus({ preventScroll: true })
    }
  }, [nav.scope])
  const found = target?.kind === 'found' ? target.object : undefined
  const unitId = target?.kind === 'device' ? target.device : found?.kind === 'unit' ? found.id : null
  const streamId = target?.kind === 'stream' ? target.id : found?.kind === 'stream' ? found.id : null
  const unit = graph?.units.find(u => u.id === unitId)
  const editable = s.drafts.some(d => d.unitId === unitId && d.canEdit)
  const canPan = !!graph && (!!c.layout || !!sampleDrawing(graph))
  const notice = found?.kind === 'stream' && !reading(s, found.id)
    ? '已定位流股，暂无当前结果可供查看。' : nav.notice
  const valveCheck = pressureFeed(s)
  const issueUnit = issue?.unitIds.length === 1 ? graph?.units.find(u => u.id === issue.unitIds[0]) : undefined
  const issueSource = issue?.streamIds.length === 1 && !issue.unitIds.length ? feedSource(s, issue.streamIds[0]) : undefined
  const problemUnit = valveCheck ?? issueUnit ?? issueSource
  const guidance = issue?.code === 'studio.pr76.basis_required'
  const message = error || (issue && !guidance && issue.message + ' · ' + issue.code)
  const recovery = s.library?.active && s.library.recovery
  const targets = issue ? [...issue.unitIds, ...issue.streamIds, ...issue.componentIds] : []

  function go(action: Action) {
    const next = navigate(nav, frame, action)
    if (next === nav) return
    wire.close()
    setMenu(undefined)
    focusOwner.current = null
    if (action.type === 'pick') {
      setNav(next)
      return
    }
    setFocused(false)
    // Explicit navigation must expose the selection actions, including Return.
    if (next.focus?.at === 'diagram') setPan(false)
    if (action.type === 'find') {
      if (tray !== 'tree' || menu === 'commands' || innerWidth < 1120) setTray(undefined)
    } else if (next.mode || next.target) setTray(undefined)
    setNav(next)
  }
  const wire = useTopology(s, !!pending || !!status.queuedView, () => {
    setMenu(undefined)
    setTray(undefined)
    setPan(false)
    setFocused(false)
    if (table || target) setNav(navigate(nav, frame, { type: 'device', device: null }))
  })
  const preceding = useRef(frame)
  useLayoutEffect(() => {
    const id = placedUnit(preceding.current, frame)
    preceding.current = frame
    if (id && !s.close) go({ type: 'pick', object: { kind: 'unit', id }, hidden: true })
  }, [frame])

  function startAdding() {
    if (!c.layout?.placeId || pending || s.close) return
    wire.close()
    document.getElementById('add-unit')?.focus({ preventScroll: true })
    setMenu(undefined)
    setTray(undefined)
    setPan(false)
    if (table || card) select(null)
    setAddRequest(n => n + 1)
  }
  const select = (device: string | null) => go({ type: 'device', device })
  const locate = (object: ObjectRef) => go({ type: 'find', object, scope: nav.scope })
  const showTable = () => go({ type: 'table', mode: table ?? 'bottom' })
  const card = cardOpen(nav)
  const stream = graph?.streams.find(s => s.id === streamId)
  const object = stream ?? unit
  const source = stream && feedSource(s, stream.id)
  const readonlyFeed = stream && graph && c.basis && !source && feedOutletOwner(materialPorts(graph, stream.id))
  const kind = stream ? 'stream' : unit?.kind === 'heater' || unit?.kind === 'feed' ? unit.kind : 'device'
  const label = unit ? unit.kind === 'feed' ? '原料进料' : unitLabel(unit.kind) : ' · 流股详情'
  const origin = target?.kind === 'stream' && target.origin
  const inspect = stream && reading(s, stream.id) ? <>
    <button onClick={() => go({ type: 'details', id: stream.id })}>
      <Icon name="fit" />{stream.tag} · 详情
    </button>
    {origin && <><span className="sep" />
      <button id="back-to-table" onClick={() => go({ type: 'return' })}><Icon name="table" />返回原表</button>
    </>}
  </> : source ? <button id="edit-feed-source" onClick={() => select(source.id)}>
    <Icon name="edit" />编辑进料规格
  </button> : readonlyFeed ? <button onClick={() => select(readonlyFeed.id)}>
    <Icon name="box" />查看进料规格
  </button> : unit && <button onClick={() => select(unit.id)}>
    <Icon name={editable ? 'edit' : 'box'} />{editable ? '编辑' : '查看设备'}
  </button>
  const quick = !card && !table && !focused && !wire.choice && (c.topology && object
    ? <>{inspect}
      {stream && <button id="edit-connection" disabled={!wire.enabled}
        onClick={() => wire.selectStream(stream.id)}><Icon name="link" />编辑连接</button>}
      <button id="delete-object" className="wire-danger" disabled={!wire.enabled || wire.busy}
        onClick={() => wire.remove(stream ? 'stream' : 'unit', object.id)}>删除…</button>
    </> : inspect)

  function closeCard() {
    root.current?.querySelector<SVGElement | HTMLElement>('.process-diagram [aria-pressed=true]')?.focus({ preventScroll: true })
    select(null)
  }
  function toggle(next?: Menu) {
    setMenu(menu === next ? undefined : next)
  }
  function focusTray(next: Tray) {
    document.querySelector<HTMLElement>(next === 'tree' ? '#finder' : '#tray .dismiss')?.focus()
  }
  function open(next: Tray, force = false, query = '') {
    if (next === 'package' && s.library?.active?.authoring && !c.basis) return
    wire.close()
    const command = menu === 'commands'
    if (tray === next && !force && !command) {
      setMenu(undefined)
      closeTray()
      return
    }
    if (next === 'help' && (menu === 'settings' || menu === 'layers')) trayOwner.current = menu
    else trayOwner.current = command ? 'command' : next === 'assist' ? 'assistant' : next
    setMenu(undefined)
    if (table) go({ type: 'table' })
    if (next === 'tree') {
      setVariables(false)
      setFilter(query)
    }
    setTray(next)
    if (next === tray) focusTray(next)
  }
  function primary() {
    switch (primaryAction(s)) {
      case 'draft': {
        const draft = s.drafts.find(d => d.dirty && d.unitId === (source?.id ?? unitId)) ?? s.drafts.find(d => d.dirty)
        if (draft) select(draft.unitId)
        break
      }
      case 'review': {
        const review = c.basis?.reviews[0]
        if (review) select(review.unitId)
        break
      }
      case 'problem':
        if (problemUnit) select(problemUnit.id)
        else if (issue?.streamIds.length === 1 && graph?.streams.some(s => s.id === issue.streamIds[0])) {
          locate({ kind: 'stream', id: issue.streamIds[0] })
        } else open('package', true)
        break
      case 'check': open('package', true); break
      case 'preflight': open('preflight', true); break
      case 'result': showTable(); break
    }
  }

  function locateIssue(item: CheckIssue) {
    if (!graph || !c.preflight?.issues.includes(item)) return
    const { unitId, streamId, port, field } = item
    if (field === 'basis') return open('package', true)
    if (unitId && port) {
      if (wire.enabled) return wire.pick({ unitId, port }, null)
      return locate({ kind: 'unit', id: unitId })
    }
    if (unitId) return go({ type: 'device', device: unitId, check: item })
    if (streamId) return locate({ kind: 'stream', id: streamId })
    if (!graph.units.length && c.layout?.placeId) startAdding()
    else open('tree', true)
  }
  // A check can finish after Esc or a switch to another panel. Release
  // that preview only after its reply, never while a confirmation is running.
  const { candidateId } = s.package
  useEffect(() => {
    if (tray !== 'package' && candidateId && !pending && c.phase === 'idle' && c.canEdit) {
      send({ command: 'discard_package', payload: { candidateId } })
    }
  }, [tray, candidateId, pending, c.phase, c.canEdit])
  function closeTray() {
    document.getElementById(trayOwner.current)?.focus()
    setTray(undefined)
  }
  useLayoutEffect(() => {
    if (focus?.at === 'diagram' || focus?.at === 'unit' || focus?.at === 'pick') {
      root.current?.querySelector<SVGElement | HTMLElement>('.process-diagram [aria-pressed=true]')?.focus({ preventScroll: true })
    } else if (focus?.at === 'variable') {
      const id = focus.balance ? 'balance-' + focus.field : focus.field
      const compact = focus.field === 'equipment-duty' && !s.drafts.find(d => d.unitId === unitId)?.equipment
      const el = document.getElementById(compact ? 'spec-value' : id)
      const tab = document.getElementById(focus.balance ? 'card-tab-1' : 'card-tab-0')
      const target = el && !el.matches(':disabled') ? el : tab
      target?.focus()
      target?.scrollIntoView({ block: 'nearest' })
    } else if (focus?.at === 'card') document.getElementById('stream-card')?.focus()
    else if (focus?.at === 'opener') document.getElementById('show-streams')?.focus()
    else if (focus?.at === 'editor') {
      const check = focus.check
      if (check && check.unitId === unitId && focusCheck(check, unit?.kind === 'feed')) return
      const invalid = root.current?.querySelector<HTMLInputElement>('.spec-fields input[aria-invalid=true]')
      const balance = root.current?.querySelector('#feed-total .feed-error')
      const selector = balance ? '.feed-fraction input' : valveCheck?.id === unitId ? '#feed-pressure' : '#spec-value'
      const editor = root.current?.querySelector<HTMLInputElement>(selector)
      const fallback = root.current?.querySelector<HTMLInputElement>('#spec-value, .equipment-spec:not([data-mode=unspecified]) input')
      const input = invalid ?? editor ?? fallback
      if (input) input.select()
      else root.current?.querySelector<HTMLButtonElement>('[data-equipment-mode][aria-pressed=true]')?.focus()
    }
  }, [focus])
  useLayoutEffect(() => {
    if (menu && menu !== 'commands') {
      root.current?.querySelector<HTMLButtonElement>('.popover button:enabled')?.focus({ preventScroll: true })
    }
  }, [menu])
  useLayoutEffect(() => {
    if (tray) focusTray(tray)
  }, [tray])
  useLayoutEffect(() => {
    if (focused) root.current?.querySelector<SVGElement | HTMLElement>('.process-diagram')?.focus()
    else if (focusOwner.current) {
      restorePanelFocus(root.current, focusOwner.current)
      focusOwner.current = null
    }
  }, [focused])

  function enterFocus() {
    wire.close()
    focusOwner.current = document.activeElement
    setFocused(true)
  }

  useEffect(() => {
    function outside(e: Event) {
      if (!menu || !(e.target instanceof Element)) return
      if (!e.target.closest('.popover, .composer, #project, #settings, #layers, #status')) setMenu(undefined)
    }
    function shortcuts(e: KeyboardEvent) {
      if (s.close || document.querySelector('dialog[open]')) return
      if (e.defaultPrevented || e.isComposing || e.keyCode === 229 || e.repeat) return
      const key = e.key.toLowerCase()
      if (graph && (e.metaKey || e.ctrlKey) && !e.shiftKey && !e.altKey && key === 's') {
        e.preventDefault()
        if (c.layout || (!pending && c.saveId && c.dirty)) {
          if (menu === 'project') document.getElementById('project')?.focus()
          setMenu(undefined)
          requestSave()
        }
        return
      }
      if (key === 'escape' && (menu || e.target === document.getElementById('command'))) {
        e.preventDefault()
        if (menu && menu !== 'commands') document.getElementById(menu)?.focus()
        else restorePanelFocus(root.current, commandOwner.current)
        setMenu(undefined)
        return
      }
      if (key === 'escape' && ((tray === 'tree' && e.target === document.getElementById('finder')) ||
          (tray === 'package' && e.target instanceof HTMLInputElement && e.target.type === 'checkbox'))) {
        e.preventDefault()
        closeTray()
        return
      }
      if (key === 'escape' && wire.choice) {
        e.preventDefault()
        wire.close()
        document.getElementById('wire-tool')?.focus()
        return
      }
      if (e.target instanceof HTMLSelectElement) return
      const search = e.target instanceof HTMLInputElement && ['command', 'finder'].includes(e.target.id)
      if ((e.target instanceof HTMLInputElement && !(search && key === 'k' && (e.metaKey || e.ctrlKey))) ||
          e.target instanceof HTMLTextAreaElement ||
          (e.target instanceof HTMLElement && e.target.isContentEditable)) return
      if (!graph || e.altKey) return
      if (c.topology && !focused && (e.metaKey || e.ctrlKey) && e.shiftKey && key === 'z') {
        e.preventDefault()
        const { redoId } = c.topology
        if (!wire.busy && redoId) send({ command: 'redo', payload: { redoId } })
        return
      }
      if (e.shiftKey && key !== '?') return
      if (focused) {
        if (key === 'escape' || (key === 'f' && !e.metaKey && !e.ctrlKey)) setFocused(false)
        return
      }
      if (e.metaKey || e.ctrlKey) {
        if (key === 'z') {
          e.preventDefault()
          if (!wire.busy && c.historyId) send({ command: 'undo', payload: { historyId: c.historyId } })
        } else if (key === 'k') {
          e.preventDefault()
          setMenu('commands')
          document.querySelector<HTMLInputElement>('#command')?.select()
        }
        return
      }
      if (menu) return
      switch (key) {
        case 'b': open('tree'); break
        case '?': open('help'); break
        case 'r':
          if (origin) go({ type: 'return' })
          else showTable()
          break
        case 'l':
          if (!wire.enabled) return
          if (wire.choice) wire.close()
          else wire.selectStream()
          break
        case 'v': case 'h':
          wire.close()
          if (canPan) setPan(key === 'h')
          break
        case 'f': if (table !== 'expanded') enterFocus(); break
        case 'escape':
          if (tray) closeTray()
          else if (table) go({ type: 'table', mode: table === 'expanded' ? 'bottom' : undefined })
          else if (target?.kind === 'stream' && target.details) go({ type: 'diagram', id: target.id })
          else if (target) closeCard()
          else setPan(false)
          break
        default: return
      }
      e.preventDefault()
    }
    window.addEventListener('keydown', shortcuts)
    window.addEventListener('pointerdown', outside)
    window.addEventListener('focusin', outside)
    return () => {
      window.removeEventListener('keydown', shortcuts)
      window.removeEventListener('pointerdown', outside)
      window.removeEventListener('focusin', outside)
    }
  })

  return <div ref={root} className={'studio' + (plain ? ' plain' : '') + (focused ? ' focus' : '')}
    onFocusCapture={e => { if (e.target.id === 'command') commandOwner.current = e.relatedTarget }}
    data-view={frame.viewId} data-session={frame.sessionId} data-phase={c.phase} data-result={result?.resultId}
    data-preflight={c.preflight?.status} data-mode={c.mode}
    data-authoring={!!s.library?.active?.authoring} data-reviewing={c.reviewingSaved}
    data-base-version={s.library?.active?.baseVersion} data-version-count={s.library?.active?.versionCount}
    data-case-schema={c.basis?.schemaVersion} data-package-bound={!!s.package.bound} data-reviews={c.basis?.reviews.length}
    data-dirty={String(c.dirty)} data-layout-dirty={String(!!c.layout?.dirty)}
    aria-busy={!!pending || (!!status.queuedView && !s.close)}>
    <main>
      {graph ? <ProcessDiagram key={nav.scope} snapshot={s} expanded={table === 'expanded'}
        addRequest={addRequest} pending={!!pending} wire={c.topology ? wire : undefined}
        panMode={canPan && pan} onFocusMode={enterFocus} focusRequest={focus}
        activeStream={streamId}
        quick={quick} clear={() => { if (!wire.choice && !table && !focused && target) select(null) }}
        onPick={object => go({ type: 'pick', object, hidden: focused || (!!tray && innerWidth < 1120) })}
        onStreamDetails={id => go({ type: 'details', id })}
        activeUnit={unit?.id} onUnit={select} /> :
        <div className="canvas empty">
          <button disabled={pending || !c.canOpen} onClick={() => send({ command: 'open_sample_copy' })}>
            {c.canOpen ? '打开样例副本' : phases[c.phase]}</button>
        </div>}
    </main>
    <WorkbenchBars key={nav.scope} frame={frame} pending={!!pending} menu={menu} toggle={toggle}
      addUnit={startAdding} queuedView={!!status.queuedView} wire={wire}
      locate={locate} filterTree={query => open('tree', true, query)}
      tray={tray} open={open} pan={canPan && pan} canPan={canPan}
      setPan={v => { wire.close(); setPan(v) }} plain={plain} setPlain={setPlain}
      primary={primary} table={!!table} showTable={showTable}
      toggleTable={() => table ? go({ type: 'table' }) : showTable()} />
    {focused && <button className="restore float" onClick={() => setFocused(false)}><Icon name="exit" />退出专注</button>}
    {(message || notice || recovery || c.layout?.warning || (c.preflight && result && c.pendingDrafts > 0)) &&
    <div className="notifications" data-obstacle="top"
      tabIndex={recovery ? 0 : undefined}>
      {c.preflight && result && c.pendingDrafts > 0 && <div role="status" className="review-note" data-applied-result="">
        结果仅含已应用规格 · {c.pendingDrafts} 项草稿未参与计算
      </div>}
      {message && <div role="alert">{message}
        {!error && targets.length > 0 && <span> · {targets.join(' / ')}</span>}
        {!error && valveCheck && <button onClick={() => select(valveCheck.id)}>核对进料绝压</button>}
        {!error && !valveCheck && problemUnit?.kind === 'feed' &&
          <button onClick={() => select(problemUnit.id)}>
            {s.drafts.some(d => d.unitId === problemUnit.id && d.feed) ? '定位进料规格' : '定位进料温度'}
          </button>}
        {!error && !valveCheck && problemUnit && s.drafts.some(d => d.unitId === problemUnit.id && d.equipment) &&
          <button onClick={() => select(problemUnit.id)}>定位单元规格</button>}
      </div>}
      {c.layout?.warning && <div role="status">{c.layout.warning}</div>}
      {recovery && <RecoveryNotice message={recovery} />}
      {notice && <div className="nav-notice" role="status">{notice}</div>}
    </div>}
    {tray && <TrayPanel tray={tray} snapshot={s} pending={pending || status.queuedView} close={closeTray}
      selection={selection} setSelection={setSelection} showFeed={select} locateIssue={locateIssue}
      target={target} locate={locate} browse={key => go({ type: 'variable', key, scope: nav.scope })}
      variables={variables} setVariables={setVariables} filter={filter} setFilter={setFilter}
      showTable={showTable} showPackage={() => open('package')} />}
    {graph && card && object && <ObjectCard key={nav.scope + '-card'}
      kind={kind} objectId={JSON.stringify([stream ? 'stream' : 'unit', object.id])} title={object.tag} label={label} close={closeCard} focus={focus}>
      {(tab, activate) => stream ? <StreamPanel graph={graph} snapshot={s} nav={nav} go={go} tab={tab} />
        : unit && <UnitPanel graph={graph} snapshot={s} unit={unit} go={go} tab={tab}
          status={status} locate={locate} showPackage={() => open('package', true)} activate={activate} wire={c.topology ? wire : undefined} />}
    </ObjectCard>}
    {graph && table && <StreamTable graph={graph} snapshot={s} nav={nav} go={go} />}
    {graph && wire.choice && <TopologyPanel graph={graph} wire={wire} />}
    {design && !s.close && <HeaterTask key={design.taskId} snapshot={s}
      task={design} pending={!!pending} error={error} />}
    {!s.close && c.topology?.preview && <TopologyReview key={c.topology.preview.previewId}
      review={c.topology.preview} pending={!!pending} error={error} />}
    {c.basis?.upgradeId ? <CaseUpgrade upgradeId={c.basis.upgradeId} pending={!!pending} closing={!!s.close} /> :
      s.close && <Departure snapshot={s} queuedView={status.queuedView} />}
  </div>
}

createRoot(document.getElementById('root')!).render(<App />)
connect()
