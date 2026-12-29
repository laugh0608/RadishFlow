import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore, type ReactNode } from 'react'
import { createRoot } from 'react-dom/client'
import { connect, current, observeCommit, send, subscribe } from './connection'
import { ProcessDiagram } from './ProcessDiagram'
import { deviceFor, type ObjectRef } from './diagramObjects'
import type { CloseChoice, FieldKey, Frame, Snapshot } from './protocol'
import { phases } from './workbenchStatus'
import { initialNavigation, primaryAction, type Menu, type Tray } from './workbenchLayout'
import { WorkbenchBars } from './WorkbenchBars'
import { TrayPanel } from './TrayPanel'
import { Icon } from './Icon'
import brand from './brand.svg'
import './studio.css'
import { StreamPanel, UnitPanel } from './StreamPanel'
import { StreamTable } from './StreamTable'
import { cardOpen, navigate, reading, reconcile, type Action } from './streamNavigation'
import { Specification } from './Specification'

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

function ObjectCard({ children, close }: { children: ReactNode, close: () => void }) {
  const ref = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const card = ref.current!
    const reveal = new ResizeObserver(() => { if (card.offsetHeight) centre() })
    // Centre on open or resize. Switching objects and editing must keep the header still.
    function centre() {
      card.classList.remove('anchored')
      // Focus mode or the narrow left tray can conceal the card during resize.
      if (!card.offsetHeight) return reveal.observe(card)
      reveal.disconnect()
      card.style.setProperty('--card-top', card.getBoundingClientRect().top + 'px')
      card.classList.add('anchored')
    }
    centre()
    window.addEventListener('resize', centre)
    return () => { reveal.disconnect(); window.removeEventListener('resize', centre) }
  }, [])
  return <div ref={ref} className="panel card" data-obstacle="right">
    <button className="bare dismiss" onClick={close} aria-label="关闭属性卡"><Icon name="x" /></button>
    {children}
  </div>
}

function Workbench({ frame, status }: { frame: Frame, status: ReturnType<typeof current> }) {
  const { pending, error } = status
  const s = frame.snapshot
  const { graph, controls: c, result, issue } = s
  const [previous, setNav] = useState(() => initialNavigation(frame, innerWidth, innerHeight))
  const [menu, setMenu] = useState<Menu>()
  const [tray, setTray] = useState<Tray>()
  const [filter, setFilter] = useState('')
  const trayOwner = useRef('')
  const [pan, setPan] = useState(false)
  const [plain, setPlain] = useState(false)
  const [focused, setFocused] = useState(false)
  const nav = reconcile(previous, frame)
  if (nav.scope !== previous.scope) {
    setNav({ ...initialNavigation(frame, innerWidth, innerHeight), notice: nav.notice })
    setMenu(undefined)
    setTray(undefined)
    setFilter('')
    setPan(false)
    setFocused(false)
  } else if (nav !== previous) setNav(nav)

  const { target, mode: table, focus } = nav
  const root = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => observeCommit(frame, root.current), [frame, table])
  const found = target?.kind === 'found' ? target.object : undefined
  const device = target?.kind === 'device' ? target.device : found?.kind === 'unit' ? deviceFor(found.id) : null
  const selected = device === 'heaterDuty' || device === 'feedTemperature' ? device : null
  const streamId = target?.kind === 'stream' ? target.id : found?.kind === 'stream' ? found.id : null
  const unit = graph?.units.find(u => u.id === device)
  const notice = found?.kind === 'stream' && !reading(s, found.id)
    ? '已定位流股，暂无当前结果可供查看。' : nav.notice
  const guidance = issue?.code === 'studio.pr76.basis_required'
  const message = error || (issue && !guidance && issue.message + ' · ' + issue.code)
  const targets = issue ? [...issue.unitIds, ...issue.streamIds, ...issue.componentIds] : []

  function go(action: Action) {
    const next = navigate(nav, frame, action)
    if (next === nav) return
    setMenu(undefined)
    if (action.type === 'pick') {
      setNav(next)
      return
    }
    setFocused(false)
    if (action.type === 'find') {
      setPan(false)
      if (tray !== 'tree' || menu === 'commands' || innerWidth < 1120) setTray(undefined)
    } else if (next.mode || next.target) setTray(undefined)
    setNav(next)
  }
  const select = (field: FieldKey | null) => go({ type: 'device', device: field })
  const locate = (object: ObjectRef) => go({ type: 'find', object, scope: nav.scope })
  const showTable = () => go({ type: 'table', mode: table ?? 'bottom' })
  const card = cardOpen(nav)
  const stream = streamId && graph?.streams.find(s => s.id === streamId)
  const origin = target?.kind === 'stream' && target.origin
  const quick = !card && !table && !focused && (stream && reading(s, stream.id) ? <>
    <button onClick={() => go({ type: 'details', id: stream.id })}>
      <Icon name="fit" />{stream.tag} · 详情
    </button>
    {origin && <><span className="sep" />
      <button id="back-to-table" onClick={() => go({ type: 'return' })}><Icon name="table" />返回原表</button>
    </>}
  </> : device && <button onClick={() => go({ type: 'device', device })}>
    <Icon name={selected ? 'edit' : 'box'} />{selected ? '编辑' : '查看设备'}
  </button>)

  function closeCard() {
    root.current?.querySelector<SVGElement>('.process-diagram [aria-pressed=true]')?.focus({ preventScroll: true })
    select(null)
  }
  function toggle(next?: Menu) {
    setMenu(menu === next ? undefined : next)
  }
  function focusTray(next: Tray) {
    document.querySelector<HTMLElement>(next === 'tree' ? '#finder' : '#tray .dismiss')?.focus()
  }
  function open(next: Tray, force = false, query = '') {
    const command = menu === 'commands'
    if (tray === next && !force && !command) {
      setMenu(undefined)
      closeTray()
      return
    }
    trayOwner.current = command ? 'command' : next === 'assist' ? 'assistant' : next
    setMenu(undefined)
    if (table) go({ type: 'table' })
    if (next === 'tree') setFilter(query)
    setTray(next)
    if (next === tray) focusTray(next)
  }
  function primary() {
    switch (primaryAction(s)) {
      case 'draft': {
        const draft = s.drafts.find(d => d.dirty)
        if (draft) select(draft.field)
        break
      }
      case 'problem':
        if (issue?.unitIds.includes('u-feed')) select('feedTemperature')
        else open('package', true)
        break
      case 'check': open('package', true); break
      case 'result': showTable(); break
    }
  }
  function closeTray() {
    document.getElementById(trayOwner.current)?.focus()
    setTray(undefined)
  }
  useLayoutEffect(() => {
    if (focus?.at === 'diagram' || focus?.at === 'unit' || focus?.at === 'pick') {
      root.current?.querySelector<SVGElement>('.process-diagram [aria-pressed=true]')?.focus({ preventScroll: true })
    } else if (focus?.at === 'card') document.getElementById('stream-card')?.focus()
    else if (focus?.at === 'opener') document.getElementById('show-streams')?.focus()
    else if (focus?.at === 'editor') document.querySelector<HTMLInputElement>('#spec-value')?.select()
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
    if (focused) root.current?.querySelector<SVGElement>('.process-diagram')?.focus()
  }, [focused])

  useEffect(() => {
    function outside(e: Event) {
      if (!menu || !(e.target instanceof Element)) return
      if (!e.target.closest('.popover, .composer, #project, #settings, #layers, #status')) setMenu(undefined)
    }
    function shortcuts(e: KeyboardEvent) {
      if (s.close || e.defaultPrevented || e.isComposing || e.keyCode === 229 || e.repeat) return
      const key = e.key.toLowerCase()
      if (key === 'escape' && menu) {
        e.preventDefault()
        document.getElementById(menu === 'commands' ? 'command' : menu)?.focus()
        setMenu(undefined)
        return
      }
      if (key === 'escape' && tray === 'tree' && e.target === document.getElementById('finder')) {
        e.preventDefault()
        closeTray()
        return
      }
      const search = e.target instanceof HTMLInputElement && ['command', 'finder'].includes(e.target.id)
      if ((e.target instanceof HTMLInputElement && !(search && key === 'k' && (e.metaKey || e.ctrlKey))) ||
          e.target instanceof HTMLTextAreaElement ||
          (e.target instanceof HTMLElement && e.target.isContentEditable)) return
      if (!graph || e.altKey || (e.shiftKey && key !== '?')) return
      if (focused) {
        if (key === 'escape' || (key === 'f' && !e.metaKey && !e.ctrlKey)) setFocused(false)
        return
      }
      if (e.metaKey || e.ctrlKey) {
        if (key === 'z') {
          e.preventDefault()
          if (!pending && c.historyId) send({ command: 'undo', payload: { historyId: c.historyId } })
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
        case 'r': showTable(); break
        case 'v': case 'h': setPan(key === 'h'); break
        case 'f': if (table !== 'expanded') setFocused(true); break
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
    data-view={frame.viewId} data-session={frame.sessionId} data-phase={c.phase} data-result={result?.resultId}
    data-dirty={String(c.dirty)} aria-busy={!!pending}>
    <main>
      {graph ? <ProcessDiagram key={nav.scope} snapshot={s} expanded={table === 'expanded'}
        panMode={pan} onFocusMode={() => setFocused(true)} focusRequest={focus}
        selected={selected} onSelect={select} activeStream={streamId}
        quick={quick} clear={() => { if (!table && !focused && target) select(null) }}
        onPick={object => go({ type: 'pick', object, hidden: focused || (!!tray && innerWidth < 1120) })}
        onStreamDetails={id => go({ type: 'details', id })}
        activeUnit={unit?.id} onUnit={device => go({ type: 'device', device })} /> :
        <div className="canvas empty">
          <button disabled={pending || !c.canOpen} onClick={() => send({ command: 'open_sample_copy' })}>
            {c.canOpen ? '打开样例副本' : phases[c.phase]}</button>
        </div>}
    </main>
    <WorkbenchBars key={nav.scope} frame={frame} pending={!!pending} menu={menu} toggle={toggle}
      locate={locate} filterTree={query => open('tree', true, query)}
      tray={tray} open={open} pan={pan} setPan={setPan} plain={plain} setPlain={setPlain}
      primary={primary} table={!!table} showTable={showTable}
      toggleTable={() => table ? go({ type: 'table' }) : showTable()} />
    {focused && <button className="restore float" onClick={() => setFocused(false)}><Icon name="exit" />退出专注</button>}
    {(message || notice) && <div className="notifications" data-obstacle="top">
      {message && <div role="alert">{message}
        {!error && targets.length > 0 && <span> · {targets.join(' / ')}</span>}
        {!error && issue?.unitIds.includes('u-feed') &&
          <button onClick={() => select('feedTemperature')}>定位进料温度</button>}
      </div>}
      {notice && <div className="nav-notice" role="status">{notice}</div>}
    </div>}
    {tray && <TrayPanel tray={tray} snapshot={s} pending={pending} close={closeTray}
      target={target} locate={locate} filter={filter} setFilter={setFilter}
      showTable={showTable} showPackage={() => open('package')} />}
    {graph && card && <ObjectCard key={nav.scope + '-card'} close={closeCard}>
      {streamId ? <StreamPanel key={streamId} graph={graph} snapshot={s} nav={nav} go={go} />
        : unit ? <UnitPanel graph={graph} snapshot={s} unit={unit} go={go} />
        : selected && <Specification snapshot={s} status={status} selected={selected} select={select}
          showResults={showTable} />}
    </ObjectCard>}
    {graph && table && <StreamTable graph={graph} snapshot={s} nav={nav} go={go} />}
    {s.close && <Departure snapshot={s} />}
  </div>
}

createRoot(document.getElementById('root')!).render(<App />)
connect()
