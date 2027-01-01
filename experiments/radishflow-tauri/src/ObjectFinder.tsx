import { useLayoutEffect, useRef, useState, type KeyboardEvent } from 'react'
import { findObjects, sameObject, type DiagramObject, type ObjectRef } from './diagramObjects'
import { Icon } from './Icon'
import type { Frame, Snapshot } from './protocol'
import { reading, type Navigation } from './streamNavigation'
import { commandChoices, type Choice, type Menu, type Tray } from './workbenchLayout'
import './finder.css'

const keyOf = (item: Choice) => 'action' in item ? item.action : JSON.stringify([item.kind, item.id, item.attachment])

// Keep focus on the input for continued typing. Track the highlighted option
// by object identity, not by the row number of an earlier snapshot.
function useChoices<T extends Choice>(id: string, query: string | undefined, items: T[], submit: (item?: T) => void) {
  const [key, highlight] = useState('')
  const index = items.findIndex(item => keyOf(item) === key)
  const active = index >= 0 ? id + '-' + index : undefined
  const composing = useRef(false)
  const ending = useRef<number | undefined>(undefined)
  useLayoutEffect(() => () => clearTimeout(ending.current), [])
  useLayoutEffect(() => highlight(''), [query])
  useLayoutEffect(() => {
    if (active) document.getElementById(active)?.scrollIntoView({ block: 'nearest' })
  }, [active])
  function confirm() {
    if (!composing.current && (!key || index >= 0)) submit(items[index])
  }
  function onKeyDown(e: KeyboardEvent<HTMLInputElement>) {
    if (composing.current || e.nativeEvent.isComposing || e.keyCode === 229) {
      e.stopPropagation()
      return
    }
    if (e.metaKey || e.ctrlKey || e.altKey || e.shiftKey) return
    if (e.key === 'Enter') {
      e.preventDefault()
      if (!e.repeat) confirm()
    } else if (items.length && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
      e.preventDefault()
      const start = index < 0 && e.key === 'ArrowUp' ? 0 : index
      const next = (start + (e.key === 'ArrowUp' ? -1 : 1) + items.length) % items.length
      highlight(keyOf(items[next]))
    }
  }
  return {
    confirm,
    input: {
      onKeyDown, 'aria-activedescendant': active,
      onCompositionStart() { clearTimeout(ending.current); composing.current = true },
      onCompositionEnd() {
        // WebKit may report the confirming Enter after compositionend.
        ending.current = window.setTimeout(() => { composing.current = false }, 0)
      },
    },
    option(item: T) {
      const i = items.indexOf(item)
      return { id: id + '-' + i, role: 'option', tabIndex: -1, 'aria-selected': i === index }
    },
  }
}

export type FinderProps = {
  snapshot: Snapshot
  target: Navigation['target']
  filter: string
  setFilter: (value: string) => void
  locate: (item: ObjectRef) => void
  showPackage: () => void
  showTable: () => void
}

export function ObjectFinder({ snapshot, target, filter, setFilter, locate, showPackage, showTable }: FinderProps) {
  const { items, exact } = findObjects(snapshot.graph, filter)
  const choices = useChoices('found', filter, items, item => {
    if (item) locate(item)
    else if (exact) locate(exact)
    else if (items.length === 1 || (!filter.trim() && items.length)) locate(items[0])
  })
  const current = (item: DiagramObject) => {
    if (target?.kind === 'found') return sameObject(target.object, item)
    if (target?.kind === 'device') return item.kind === 'unit' && item.id === target.device
    return sameObject(target, item)
  }
  return <div className="finder">
    <h2><Icon name="tree" />工程浏览器</h2>
    <input id="finder" aria-label="搜索工程" placeholder="搜索位号或名称" autoComplete="off" spellCheck={false}
      role="combobox" aria-expanded="true" aria-controls="results" value={filter}
      onChange={e => setFilter(e.target.value)} {...choices.input} />
    <div id="results" role="listbox" aria-label="画布对象">
      {(['unit', 'stream'] as const).map(kind => {
        const group = items.filter(o => o.kind === kind)
        return group.length > 0 && <div key={kind} role="group" aria-labelledby={'group-' + kind}>
          <div className="sub" id={'group-' + kind}>{kind === 'unit' ? '单元与标注' : '物流'}<span>{group.length}</span></div>
          {group.map(item => {
            const stream = kind === 'stream' && reading(snapshot, item.id)
            return <button key={keyOf(item)} {...choices.option(item)} aria-current={current(item)}
              data-object={item.id} title={item.name + ' · ' + item.id} onClick={() => locate(item)}>
              <Icon name={kind === 'unit' ? 'box' : 'flow'} />
              <strong>{item.tag}</strong><span>{item.label}</span>
              {stream && <small>{stream.totalMolarFlowMolS.toFixed(4)} mol/s</small>}
            </button>
          })}
        </div>
      })}
      {!items.length && <p role="status">{!filter.trim() && snapshot.library?.active?.authoring
        ? '空白流程中还没有设备或流股。' : '未找到对象。试试设备类型或完整位号。'}</p>}
    </div>
    {filter.trim() && items.length > 1 && !exact &&
      <small role="status">有多个匹配，请点击或用 ↑ ↓ 选择后按回车。</small>}
    <div className="finder-links">
      {(!snapshot.library?.active?.authoring || snapshot.controls.basis) && <button onClick={showPackage}><Icon name="lab" />物性与组分</button>}
      <button onClick={showTable}><Icon name="table" />流股表</button>
    </div>
  </div>
}

export type LookupProps = {
  locate: (item: ObjectRef) => void
  filterTree: (query: string) => void
}

type ComposerProps = LookupProps & {
  menu?: Menu
  toggle: (menu?: Menu) => void
  open: (tray: Tray) => void
  showTable: () => void
  tray?: Tray
  frame: Frame
}

export function Composer({ menu, toggle, open, showTable, tray, frame, locate, filterTree }: ComposerProps) {
  const [query, setQuery] = useState('')
  const input = useRef<HTMLInputElement>(null)
  const active = menu === 'commands'
  const { graph } = frame.snapshot
  const authoring = frame.snapshot.library?.active?.authoring
  const { items, match, filter } = commandChoices(graph, query, authoring && !frame.snapshot.controls.basis)
  const choices = useChoices('choice', active ? query : undefined, active ? items : [], item => {
    if (!graph) return
    const selected = item ?? match
    if (selected) choose(selected)
    else if (filter) {
      filterTree(filter)
      setQuery('')
    } else if (!active) toggle('commands')
  })
  useLayoutEffect(() => {
    if (active) input.current?.focus()
  }, [active])
  function choose(item: Choice) {
    if (!('action' in item)) locate(item)
    else if (item.action === 'table') showTable()
    else open(item.action)
    setQuery('')
  }
  return <div className="float bar composer">
    <button className="ask" id="assistant" aria-expanded={tray === 'assist'} onClick={() => open('assist')}>
      <Icon name="spark" />建模助手</button>
    <input ref={input} id="command" aria-label="查找对象或输入命令" autoComplete="off" spellCheck={false}
      placeholder="搜索位号或输入命令…" value={query} aria-expanded={active} role="combobox"
      aria-controls={active ? 'suggestions' : undefined}
      onClick={() => { if (!active) toggle('commands') }}
      onChange={e => { setQuery(e.target.value); if (!active) toggle('commands') }}
      {...choices.input} />
    {query.trim() ? <button className="bare send" disabled={!graph} aria-label="执行命令"
      onClick={choices.confirm}><Icon name="send" /></button> : <kbd>⌘ K</kbd>}
    {active && <div className="popover" id="suggestions" role="listbox" aria-label="本地命令与对象">
      {items.length ? <>
        <div className="sub">本地命令与对象</div>
        {items.map(item => <button key={keyOf(item)} {...choices.option(item)} disabled={!graph}
          onClick={() => choose(item)}>
          {'action' in item ? <>{item.label}<kbd>{item.key}</kbd></> :
            <><Icon name={item.kind === 'unit' ? 'box' : 'flow'} />{item.tag}<small>{item.label}</small></>}
        </button>)}
      </> : <small role="status">未找到对象或命令。{authoring ? '试试「工程浏览器」。' : '试试「S-04」「加热器」或「流股表」。'}</small>}
    </div>}
  </div>
}
