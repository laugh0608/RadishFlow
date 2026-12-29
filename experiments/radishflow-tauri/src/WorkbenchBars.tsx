import { useLayoutEffect, useRef, useState } from 'react'
import { send } from './connection'
import { Icon } from './Icon'
import brand from './brand.svg'
import type { Frame } from './protocol'
import { phaseLabel, primaryAction, suggestions, type Menu, type Tray } from './workbenchLayout'
import { workbenchStatus } from './workbenchStatus'

type Props = {
  frame: Frame
  pending: boolean
  table: boolean
  tray?: Tray
  open: (tray: Tray) => void
  menu?: Menu
  toggle: (menu?: Menu) => void
  pan: boolean
  setPan: (pan: boolean) => void
  plain: boolean
  setPlain: (plain: boolean) => void
  showTable: () => void
  toggleTable: () => void
  primary: () => void
}

function Calculation({ frame, pending, primary, menu, toggle }: Props) {
  const s = frame.snapshot
  const c = s.controls
  const action = primaryAction(s)
  const { status, cancelling } = workbenchStatus(s)
  const label = phaseLabel(s)
  const warn = action === 'check' || action === 'problem' || action === 'draft' || c.mode === 'paused'
  const resume = <button id="resume-auto" className={action === 'resume' ? 'primary' : ''}
    disabled={pending || !c.canResume} onClick={() => {
      toggle()
      send({ command: 'resume_auto' })
    }}><Icon name="play" />恢复自动计算</button>
  const actions = {
    result: ['table', '查看结果'], check: ['check', '检查'], draft: ['edit', '查看草稿'],
    problem: ['warn', '查看问题'], busy: ['stop', cancelling ? '取消中…' : '处理中…'],
    wait: ['play', '等待计算…'],
  } as const
  function button() {
    if (action === 'resume') return resume
    const runId = c.runId
    if (action === 'cancel') return <button id="cancel-run" className="primary halt"
      key={JSON.stringify([frame.viewId, frame.sessionId, runId])} disabled={pending}
      onClick={() => runId && send({ command: 'cancel_run', payload: { runId } })}>
      <Icon name="stop" />取消计算</button>
    const [icon, name] = actions[action]
    return <button id="primary-action" className="primary" disabled={
      !s.graph || pending || action === 'busy' || action === 'wait'
    } onClick={primary}><Icon name={icon} />{name}</button>
  }
  return <div className="float bar runzone">
    <button id="status" className={warn ? 'warn' : 'good'} title={status}
      aria-label={'计算状态与暂停设置 · ' + status} aria-expanded={menu === 'status'}
      onClick={() => toggle('status')}>
      <i className="dot" /><span role="status">{label}</span><Icon name="down" />
    </button>
    {button()}
    <button id="settings" className="bare" aria-expanded={menu === 'settings'}
      title="显示设置与帮助" aria-label="显示设置与帮助" onClick={() => toggle('settings')}><Icon name="settings" /></button>
    {menu === 'status' && <div className="popover" role="group" aria-label="计算状态">
      <strong>{status}</strong>
      <small>已连接 · 本地 Rust 会话</small>
      {c.canPause && !c.runId && <button id="pause-auto" disabled={pending}
        onClick={() => { toggle(); send({ command: 'pause_auto' }) }}>
        <Icon name="pause" />暂停自动计算</button>}
      {c.canResume && action === 'result' && resume}
      <button id="sync" disabled={pending} onClick={() => { toggle(); send({ command: 'get_snapshot' }) }}>
        <Icon name="refresh" />刷新工作台快照</button>
    </div>}
  </div>
}

function Project({ frame, menu, toggle, open, pending }: Props) {
  const { graph, controls: c } = frame.snapshot
  const saved = c.dirty ? '有未保存修改' : c.savedSha256 ? '已保存' : '样例副本'
  const { saveId } = c
  return <div className="float bar brand">
    <button aria-label="工程浏览器" disabled={!graph} className="logo" onClick={() => open('tree')}>
      <img src={brand} alt="" /></button>
    <span className="word">RadishFlow</span><i className="sep" />
    <button id="project" aria-expanded={menu === 'project'} onClick={() => toggle('project')}
      title={'工程菜单 · ' + saved + (c.copyName ? ' · ' + c.copyName : '')}>
      四组分闪蒸{c.dirty && <i className="dot warn" aria-label="有未保存修改" />}<Icon name="down" />
    </button>
    {menu === 'project' && <div className="popover" role="group" aria-label="工程菜单">
      <strong>{c.reviewingSaved ? '查阅中' : '样例副本'} · {saved}{graph && ' · 修订 ' + graph.revision}</strong>
      {c.copyName && <small className="copy-name">保存至 {c.copyName}</small>}
      {c.pendingDrafts > 0 && <small>{c.pendingDrafts} 项草稿未应用，保存仅写入已应用的规格。</small>}
      <button id="save" disabled={pending || !saveId || !c.dirty} onClick={() => {
        toggle()
        if (saveId) send({ command: 'save_copy', payload: { saveId } })
      }}><Icon name="save" />保存副本</button>
      <button id="open-saved" disabled={pending || !c.canOpenSaved} onClick={() => {
        toggle()
        send({ command: 'open_saved_copy' })
      }}><Icon name="folder" />打开已保存副本…</button>
      <small>{c.canOpenSaved ? '选择 acyclic.rfproj.json，在独立副本中查阅。' :
        '切换前请先处理草稿、保存修改并等待后台任务结束。'}</small>
    </div>}
  </div>
}

function Composer({ menu, toggle, open, showTable, tray, frame }: Props) {
  const [query, setQuery] = useState('')
  const input = useRef<HTMLInputElement>(null)
  const items = suggestions(query)
  const active = menu === 'commands'
  useLayoutEffect(() => {
    if (active) input.current?.focus()
  }, [active])
  function choose(action: typeof items[number]['action']) {
    if (action === 'table') showTable()
    else open(action)
    setQuery('')
  }
  return <div className="float bar composer">
    <button className="ask" id="assistant" aria-expanded={tray === 'assist'} onClick={() => open('assist')}>
      <Icon name="spark" />建模助手</button>
    <input ref={input} id="command" aria-label="查找工作台命令" autoComplete="off"
      placeholder="搜索工作台命令…" value={query} aria-expanded={active} role="combobox"
      aria-controls={active ? 'suggestions' : undefined} aria-haspopup="dialog"
      onClick={() => { if (!active) toggle('commands') }}
      onChange={e => { setQuery(e.target.value); if (!active) toggle('commands') }}
      onKeyDown={e => {
        if (e.nativeEvent.isComposing || e.keyCode === 229 || e.repeat) return
        if (e.key === 'Enter') {
          e.preventDefault()
          if (items.length === 1 && frame.snapshot.graph) choose(items[0].action)
          else if (!active) toggle('commands')
        } else if (e.key === 'ArrowDown' && active) {
          e.preventDefault()
          document.querySelector<HTMLButtonElement>('#suggestions button')?.focus()
        }
      }} />
    <kbd>⌘ K</kbd>
    {active && <div className="popover" id="suggestions" role="dialog" aria-label="工作台命令">
      {items.length ? items.map(item => <button key={item.action} disabled={!frame.snapshot.graph}
        onClick={() => choose(item.action)}>{item.label}<kbd>{item.key}</kbd></button>) :
        <small>未找到命令。可输入「流股表」「工程浏览器」「PR76」或「使用帮助」。</small>}
    </div>}
  </div>
}

export function WorkbenchBars(props: Props) {
  const { menu, toggle, frame, pending, open, table, tray, pan, setPan, toggleTable, plain, setPlain } = props
  const { graph, controls: { historyId } } = frame.snapshot
  const display = <div className="popover" role="group" aria-label="显示设置">
    <button aria-pressed={!plain} onClick={() => setPlain(!plain)}>
      <Icon name="grid" />点阵网格{!plain && <Icon name="check" />}</button>
    <small>关键值取自已应用规格。蓝色表示气相，绿色表示液相。</small>
    <button onClick={() => open('help')}><Icon name="help" />使用帮助</button>
  </div>
  return <>
    <header className="rail top">
      <Project {...props} />
      {graph && <div className="ministatus">主流程图 <span>/</span> {graph.units.length} 个单元 · {graph.streams.length} 股物流
        <span>/</span> PR76 合成样例</div>}
      <div className="float bar tools" role="group" aria-label="画布工具">
        <button className="bare" aria-label="选择与编辑" aria-pressed={!pan} title="选择与编辑 · V" onClick={() => setPan(false)}>
          <Icon name="pointer" /></button>
        <button className="bare" aria-label="平移" aria-pressed={pan} title="平移 · H 或按住空格" onClick={() => setPan(true)}>
          <Icon name="hand" /></button>
        <i className="sep" />
        <button disabled title="当前样例不支持添加设备"><Icon name="add" />添加设备</button>
        <button className="bare" disabled title="当前样例不支持连接物流" aria-label="连接物流"><Icon name="link" /></button>
        <button className="bare" disabled title="当前样例不支持标注" aria-label="添加标注"><Icon name="text" /></button>
        <i className="sep" />
        <button id="undo" className="bare" disabled={!historyId || pending} aria-label="撤销" title="撤销 · ⌘ Z"
          onClick={() => historyId && send({ command: 'undo', payload: { historyId } })}><Icon name="undo" /></button>
        <button className="bare" disabled title="当前样例不支持重做" aria-label="重做"><Icon name="redo" /></button>
        <i className="sep" />
        <button id="show-streams" className="bare" disabled={!graph} aria-label="流股表" aria-pressed={table}
          title="流股表与结果 · R" onClick={toggleTable}><Icon name="table" /></button>
        <button id="tree" className="bare" aria-label="工程浏览器" disabled={!graph} aria-expanded={tray === 'tree'}
          title="工程浏览器 · B" onClick={() => open('tree')}><Icon name="tree" /></button>
      </div>
      <Calculation {...props} />
      {menu === 'settings' && display}
    </header>
    <div className="rail bottom-bar">
      <div className="float bar base">
        <button id="package" disabled={!graph} aria-expanded={tray === 'package'}
          title="物性包与合成组分" onClick={() => open('package')}><Icon name="lab" />PR76</button>
        <i className="sep" />
        <button id="layers" aria-expanded={menu === 'layers'} onClick={() => toggle('layers')} title="图层与标注">
          <Icon name="layers" />关键值</button>
        <i className="sep" />
        <button id="help" className="bare" title="使用帮助 · ?" aria-label="使用帮助" onClick={() => open('help')}>
          <Icon name="help" /></button>
        {menu === 'layers' && display}
      </div>
      <Composer {...props} />
    </div>
  </>
}
