import { useState } from 'react'
import { VersionDialog, type VersionMode } from './VersionDialog'
import { ModelVersionDialog } from './ModelVersionDialog'
import { Composer, type LookupProps } from './ObjectFinder'
import { requestSave, send } from './connection'
import { Icon } from './Icon'
import brand from './brand.svg'
import type { Frame } from './protocol'
import { phaseLabel, primaryAction, type Menu, type Tray } from './workbenchLayout'
import { unsaved, workbenchStatus } from './workbenchStatus'
import { baseline } from './caseReview'
import type { Wiring } from './ModelTopology'

type Props = LookupProps & {
  frame: Frame
  pending: boolean
  table: boolean
  tray?: Tray
  open: (tray: Tray) => void
  menu?: Menu
  toggle: (menu?: Menu) => void
  pan: boolean
  canPan: boolean
  addUnit: () => void
  wire: Wiring
  queuedView: boolean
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
  const authoring = s.library?.active?.authoring
  const { status, cancelling } = workbenchStatus(s)
  const label = phaseLabel(s)
  const warn = action === 'check' || action === 'problem' || action === 'draft' || c.mode === 'paused' ||
    !!authoring && c.preflight?.status !== 'ready'
  const resume = <button id="resume-auto" className={action === 'resume' ? 'primary' : ''}
    disabled={pending || !c.canResume} onClick={() => {
      toggle()
      send({ command: 'resume_auto' })
    }}><Icon name="play" />恢复自动计算</button>
  const actions = {
    result: ['table', '查看结果'], check: ['check', '检查'], draft: ['edit', '查看草稿'],
    review: ['warn', '复核进料'], problem: ['warn', '查看问题'], busy: ['stop', cancelling ? '取消中…' : '处理中…'],
    wait: ['play', '等待计算…'], preflight: ['check', '预检清单'],
  } as const
  function button() {
    if (action === 'authoring') return null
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
      aria-label={(authoring ? '建模状态 · ' : '计算状态与暂停设置 · ') + status} aria-expanded={menu === 'status'}
      onClick={() => toggle('status')}>
      <i className="dot" /><span role="status">{label}</span><Icon name="down" />
    </button>
    {button()}
    <button id="settings" className="bare" aria-expanded={menu === 'settings'}
      title="显示设置与帮助" aria-label="显示设置与帮助" onClick={() => toggle('settings')}><Icon name="settings" /></button>
    {menu === 'status' && <div className="popover" role="group" aria-label={authoring ? '建模状态' : '计算状态'}>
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

function Project({ frame, menu, toggle, open, pending, version, queuedView }: Props & { version: (mode: VersionMode) => void }) {
  const { graph, controls: c, library } = frame.snapshot
  const active = library?.active
  const changes = unsaved(c, queuedView)
  const saved = changes ?? (active || c.savedSha256 ? '已保存' : '样例副本')
  const title = active?.name ?? '四组分闪蒸'
  const { saveId } = c
  function dismiss() {
    document.getElementById('project')?.focus({ preventScroll: true })
    toggle()
  }
  return <div className="float bar brand">
    <button aria-label="工程浏览器" disabled={!graph} className="logo" onClick={() => open('tree')}>
      <img src={brand} alt="" /></button>
    <span className="word">RadishFlow</span><i className="sep" />
    <button id="project" aria-expanded={menu === 'project'} onClick={() => toggle('project')}
      aria-label={active ? '工程菜单 · ' + title : undefined}
      title={'工程菜单 · ' + saved + (active ? ' · ' + title : c.copyName ? ' · ' + c.copyName : '')}>
      <span className="project-name" dir="auto">{title}</span>
      {changes && <i className="dot warn" aria-label={changes} />}<Icon name="down" />
    </button>
    {menu === 'project' && <div className="popover" role="group" aria-label="工程菜单">
      {active ? <>
        <strong dir="auto">{title}</strong>
        <small>{c.reviewingSaved && '查阅中 · '}{saved}<br />上次保存 · {baseline(active)}</small>
      </> : <>
        <strong>{c.reviewingSaved ? '查阅中' : '样例副本'} · {saved}{graph && ' · 修订 ' + graph.revision}</strong>
        {c.copyName && <small className="copy-name">保存至 {c.copyName}</small>}
      </>}
      {c.layout?.warning && <small role="status">{c.layout.warning}</small>}
      {c.pendingDrafts > 0 && <small>{c.pendingDrafts} 项草稿未应用，保存仅写入已应用的规格。</small>}
      <button id="save" aria-keyshortcuts="Meta+S Control+S" disabled={pending || (!saveId && !queuedView) || !changes} onClick={() => {
        dismiss()
        requestSave()
      }}><Icon name="save" />{active ? c.layout && !c.dirty && changes ? '保存布局' : '保存案例' : '保存副本'}<kbd aria-hidden="true">⌘ S</kbd></button>
      {active && (library.history || library.modelHistory) && <>
        <button id="save-version" disabled={pending || queuedView} onClick={() => { dismiss(); version('save') }}>
          <Icon name="layers" />另存为新版本…</button>
        <button id="version-history" disabled={pending || queuedView} onClick={() => { dismiss(); version('history') }}>
          <Icon name="tree" />版本历史…</button>
      </>}
      {!active && <>
        <button id="open-saved" disabled={pending || !c.canOpenSaved} onClick={() => {
          dismiss()
          send({ command: 'open_saved_copy' })
        }}><Icon name="folder" />打开已保存副本…</button>
        <small>{c.canOpenSaved ? '选择 acyclic.rfproj.json，在独立副本中查阅。' :
          '切换前请先处理草稿、保存修改并等待后台任务结束。'}</small>
      </>}
      {library && <button id="close-case" disabled={pending || !c.canEdit} onClick={() => {
        dismiss()
        send({ command: 'close_case' })
      }}><Icon name="x" />关闭案例</button>}
    </div>}
  </div>
}

export function WorkbenchBars(props: Props) {
  const { menu, toggle, frame, pending, open, table, tray, pan, setPan, toggleTable, plain, setPlain } = props
  const { graph, controls, library } = frame.snapshot
  const { historyId, layout } = controls
  const redoId = controls.topology?.redoId
  const { wire } = props
  const [mode, setMode] = useState<VersionMode>()
  const authoring = library?.active?.authoring
  const unavailable = authoring ? '当前暂不支持' : '当前样例不支持'
  const display = <div className="popover" role="group" aria-label="显示设置">
    <button aria-pressed={!plain} onClick={() => setPlain(!plain)}>
      <Icon name="grid" />点阵网格{!plain && <Icon name="check" />}</button>
    {!authoring && <small>关键值取自已应用规格。蓝色表示气相，绿色表示液相。</small>}
    <button onClick={() => open('help')}><Icon name="help" />使用帮助</button>
  </div>
  return <>
    <header className="rail top">
      <Project {...props} version={setMode} />
      {graph && <div className="ministatus">{library?.active
        ? <>{unsaved(controls, props.queuedView) ?? '已保存'} <span>/</span> 上次保存 · {baseline(library.active)}</>
        : <>主流程图 <span>/</span> {graph.units.length} 个单元 · {graph.streams.length} 股物流
          <span>/</span> {props.canPan ? 'PR76 合成样例' : '对象清单'}</>}</div>}
      <div className="float bar tools" role="group" aria-label="画布工具">
        <button className="bare" aria-label="选择与编辑" aria-pressed={!pan && !wire.choice} title="选择与编辑 · V" onClick={() => setPan(false)}>
          <Icon name="pointer" /></button>
        <button className="bare" aria-label="平移" disabled={!props.canPan} aria-pressed={pan} title="平移 · H 或按住空格" onClick={() => setPan(true)}>
          <Icon name="hand" /></button>
        <i className="sep" />
        <button id="add-unit" disabled={pending || !layout?.placeId} onClick={props.addUnit}
          title={layout ? controls.pendingDrafts ? '请先处理未应用的草稿' : '选择设备并放置到画布' : unavailable + '添加设备'}>
          <Icon name="add" />添加设备</button>
        <button id="wire-tool" className="bare" disabled={!wire.enabled || pending}
          title={!authoring ? unavailable + '连接物流' : controls.pendingDrafts ? '请先处理未应用的草稿'
            : wire.enabled ? '连接物流 · L' : '请先放置设备'}
          aria-pressed={!!wire.choice} aria-label="连接物流" aria-keyshortcuts="L"
          onClick={() => wire.choice ? wire.close() : wire.selectStream()}><Icon name="link" /></button>
        <button className="bare" disabled title={unavailable + '标注'} aria-label="添加标注"><Icon name="text" /></button>
        <i className="sep" />
        <button id="undo" className="bare" disabled={!historyId || wire.busy} aria-label="撤销" title="撤销 · ⌘ Z"
          onClick={() => historyId && send({ command: 'undo', payload: { historyId } })}><Icon name="undo" /></button>
        <button id="redo" className="bare" disabled={!redoId || wire.busy}
          title={authoring ? '重做 · ⇧ ⌘ Z' : unavailable + '重做'} aria-label="重做"
          aria-keyshortcuts="Meta+Shift+Z Control+Shift+Z"
          onClick={() => redoId && send({ command: 'redo', payload: { redoId } })}><Icon name="redo" /></button>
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
        <button id="package" disabled={!graph || (authoring && !controls.basis)} aria-expanded={tray === 'package'}
          title="物性包与合成组分"
          onClick={() => open('package')}><Icon name="lab" />PR76</button>
        <i className="sep" />
        {controls.preflight && <>
          <button id="preflight" className={controls.preflight.status === 'ready' ? 'good' : 'warn'}
            disabled={!!frame.snapshot.package.candidate} aria-expanded={tray === 'preflight'}
            title="自动计算预检清单" onClick={() => open('preflight')}>
            <Icon name="check" />预检{controls.preflight.issues.length || ''}
          </button>
          <i className="sep" />
        </>}
        <button id="layers" aria-expanded={menu === 'layers'} onClick={() => toggle('layers')} title="图层与标注">
          <Icon name="layers" />{authoring ? <span className="model-display">显示设置</span> : '关键值'}</button>
        <i className="sep" />
        <button id="help" className="bare" title="使用帮助 · ?" aria-label="使用帮助" onClick={() => open('help')}>
          <Icon name="help" /></button>
        {menu === 'layers' && display}
      </div>
      <Composer {...props} />
    </div>
    {mode && graph && library?.active && library.modelHistory && <ModelVersionDialog mode={mode}
      frame={frame} graph={graph} history={library.modelHistory} active={library.active}
      locate={props.locate} close={() => setMode(undefined)} />}
    {mode && graph && library?.active && library.history && <VersionDialog mode={mode}
      frame={frame} graph={graph} history={library.history} active={library.active} close={() => setMode(undefined)} />}
  </>
}
