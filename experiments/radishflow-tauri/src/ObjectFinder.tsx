import { useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent } from 'react'
import { findObjects, sameObject, type DiagramObject, type ObjectRef } from './diagramObjects'
import { filterVariables, variableRows, type VariableRow } from './variableBrowser'
import { valueText } from './streamValues.ts'
import { Icon } from './Icon'
import type { Frame, Snapshot } from './protocol'
import { reading, type Navigation } from './streamNavigation'
import { commandChoices, type Choice, type Menu, type Tray } from './workbenchLayout'
import './finder.css'

const keyOf = (item: Choice | VariableRow) => 'action' in item ? item.action :
  'source' in item ? item.key : JSON.stringify([item.kind, item.id, item.attachment])

// Keep focus on the input for continued typing. Track the highlighted option
// by object identity, not by the row number of an earlier snapshot.
function useChoices<T extends Choice | VariableRow>(id: string, query: string | undefined, items: T[], submit: (item?: T) => void) {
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
    option(item: T, i = items.indexOf(item)) {
      return { id: id + '-' + i, role: 'option', tabIndex: -1, 'aria-selected': i === index }
    },
  }
}

export type FinderProps = {
  snapshot: Snapshot
  variables: boolean
  setVariables: (active: boolean) => void
  browse: (key: string) => void
  target: Navigation['target']
  filter: string
  setFilter: (value: string) => void
  locate: (item: ObjectRef) => void
  showPackage: () => void
  showTable: () => void
}

export function ObjectFinder(props: FinderProps) {
  const { variables, setVariables, showPackage, showTable, snapshot } = props
  useLayoutEffect(() => { document.getElementById('finder')?.focus() }, [variables])
  return <div className="finder">
    <h2><Icon name="tree" />工程浏览器</h2>
    <div className="finder-mode" role="group" aria-label="浏览内容">
      <button aria-pressed={!variables} onClick={() => setVariables(false)}>对象</button>
      <button id="browse-variables" aria-pressed={variables} onClick={() => setVariables(true)}>变量</button>
    </div>
    {variables ? <Variables {...props} /> : <Objects {...props} />}
    <div className="finder-links">
      {(!snapshot.library?.active?.authoring || snapshot.controls.basis) && <button onClick={showPackage}><Icon name="lab" />物性与组分</button>}
      <button onClick={showTable}><Icon name="table" />流股表</button>
    </div>
  </div>
}

function Objects({ snapshot, target, filter, setFilter, locate }: FinderProps) {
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
  return <>
    <input id="finder" aria-label="搜索工程" placeholder="搜索位号或名称" autoComplete="off" spellCheck={false}
      role="combobox" aria-expanded="true" aria-controls="results" value={filter}
      onChange={e => setFilter(e.target.value)} {...choices.input} />
    <div id="results" role="listbox" aria-label="画布对象">
      {(['unit', 'stream'] as const).map(kind => {
        const group = items.filter(o => o.kind === kind)
        return group.length > 0 && <div key={kind} role="group" aria-labelledby={'group-' + kind}>
          <div className="sub" id={'group-' + kind}>{kind === 'unit' ? '单元' : '物流'}<span>{group.length}</span></div>
          {group.map(item => {
            const stream = kind === 'stream' && reading(snapshot, item.id)
            return <button key={keyOf(item)} {...choices.option(item)} aria-current={current(item)}
              data-object={item.id} title={item.name + ' · ' + item.id} onClick={() => locate(item)}>
              <Icon name={kind === 'unit' ? 'box' : 'flow'} />
              <strong>{item.tag}</strong><span>{item.label}</span>
              {stream && <small>{valueText(stream.totalMolarFlowMolS, 4)} mol/s</small>}
            </button>
          })}
        </div>
      })}
      {!items.length && <p role="status">{!filter.trim() && snapshot.library?.active?.authoring
        ? '空白流程中还没有设备或流股。' : '未找到对象。试试设备类型或完整位号。'}</p>}
    </div>
    {filter.trim() && items.length > 1 && !exact &&
      <small role="status">有多个匹配，请点击或用 ↑ ↓ 选择后按回车。</small>}
  </>
}

function Variables({ snapshot, target, browse, locate }: FinderProps) {
  const [query, setQuery] = useState('')
  const [onlySelected, selectOnly] = useState(false)
  const rows = useMemo(() => variableRows(snapshot), [snapshot])
  const selected: ObjectRef | undefined = target?.kind === 'found' ? target.object :
    target?.kind === 'device' ? { kind: 'unit', id: target.device } : target
  const current = selected && rows.find(row => sameObject(selected, row.object))?.object
  const items = onlySelected && !current ? [] : filterVariables(rows, query, onlySelected ? current : undefined)
  const activate = (row: VariableRow) => {
    if ((row.source === '流股结果' && !snapshot.result) || (row.source === '能量收支' && row.value == null)) {
      locate(row.object)
    } else browse(row.key)
  }
  const choices = useChoices('variable', query, items, item => {
    if (item) activate(item)
    else if (items.length === 1) activate(items[0])
  })
  return <>
    <input id="finder" aria-label="搜索变量" placeholder="位号、变量、来源或单位" autoComplete="off" spellCheck={false}
      role="combobox" aria-expanded="true" aria-controls="variables" value={query}
      onChange={e => setQuery(e.target.value)} {...choices.input} />
    <div className="variable-filter">
      <button disabled={!current && !onlySelected} aria-pressed={onlySelected}
        onClick={() => selectOnly(!onlySelected)} title={current?.id}>
        {onlySelected && !current ? '显示全部' : '仅当前对象' + (current ? ' · ' + current.tag : '')}
      </button>
      <span role="status">{items.length} 项</span>
    </div>
    <div className="variable-origin">
      {snapshot.result ? '当前结果 · ' + snapshot.result.resultId : '暂无当前结果'}
      {!!snapshot.controls.pendingDrafts && ' · 不含草稿'}
    </div>
    <div id="variables" role="listbox" aria-label="工程变量">
      {items.map((row, index) => {
        const { object, label, note, source, unit, value } = row
        return <button key={row.key} {...choices.option(row, index)} aria-current={sameObject(selected, object)}
          data-object={object.id} data-source={source} data-field={row.field}
          title={[object.name, object.id, source, label, value == null ? note : value + ' ' + unit].join(' · ')}
          onClick={() => activate(row)}>
          <span>{object.tag} · {source}</span>
          <strong>{label}</strong>
          <span className="variable-value">{valueText(value)} {unit}</span>
          {note && <small>{note}</small>}
        </button>
      })}
      {!items.length && <p>{!rows.length ? '当前工程没有可浏览的变量。' :
        onlySelected && !current ? '原对象已失效，请显示全部。' : '未找到匹配变量。'}</p>}
    </div>
  </>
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
