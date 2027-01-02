import { useLayoutEffect, useMemo, useRef, type ClipboardEvent, type KeyboardEvent, type MouseEvent } from 'react'
import { Icon } from './Icon'
import { materialRoutes } from './materialPorts'
import type { GraphView, Snapshot, StepView } from './protocol'
import type { Action, Navigation } from './streamNavigation'
import { moveCell, streamColumns, type Cell } from './streamGrid'
import { findCell, followGridResize, gridCell, restoreTable, revealCell } from './streamGridFocus'
import { comparisonOptions } from './streamComparison'
import { PairTable } from './PairTable'
import { StreamRow } from './StreamRows'
import { streamRows, valueText } from './streamValues'
import { plainActivation } from './workbenchKeys'
import './streams.css'

type Props = {
  snapshot: Snapshot
  graph: GraphView
  nav: Navigation
  go: (action: Action) => void
}

function Balances({ graph, steps }: { graph: GraphView, steps: StepView[] }) {
  return <div className="balances">
    <h3>单元能量收支 <span>焓流、热负荷与残差以 W 计</span></h3>
    <div className="grid-scroll">
      <table aria-label="单元能量收支">
        <thead><tr>
          {['设备', '入口焓流', '出口焓流', '热负荷', '残差', '归一化残差'].map(h => <th key={h}>{h}</th>)}
        </tr></thead>
        <tbody>{steps.map(({ unitId, energyBalance: b }) => <tr key={unitId}>
          <td>{graph.units.find(u => u.id === unitId)?.tag ?? unitId}</td>
          {[b?.inletEnthalpyFlowW, b?.outletEnthalpyFlowW, b?.heatDutyW, b?.residualW, b?.scaledResidual]
            .map((x, i) => <td key={i} title={x?.toString()}>{valueText(x)}</td>)}
        </tr>)}</tbody>
      </table>
    </div>
  </div>
}

// Keep the browser's native drag selection. For a collapsed selection copy the
// focused cell, without requesting a clipboard permission from the host.
function copyCell(e: ClipboardEvent<HTMLTableElement>) {
  if (!(e.target instanceof HTMLTableCellElement) || !e.target.hasAttribute('tabindex') ||
      !window.getSelection()?.isCollapsed) return
  e.clipboardData.setData('text/plain', e.target.textContent ?? '')
  e.preventDefault()
}

export function StreamTable({ graph, snapshot, nav, go }: Props) {
  const grid = useRef<HTMLDivElement>(null)
  const page = useRef<HTMLDivElement>(null)
  const expanded = nav.mode === 'expanded'
  const selected = nav.target?.kind === 'stream' ? nav.target.id : null
  const mix = nav.tab === 'composition'
  const heaters = graph.units.filter(u => u.kind === 'heater')
  const duty = heaters.length === 1 ? heaters[0].heatDutyW : undefined
  const columns = useMemo(() => streamColumns(nav.tab, graph.components), [nav.tab, graph.components])
  const routes = useMemo(() => materialRoutes(graph), [graph])
  const rows = useMemo(() => streamRows(graph, snapshot), [graph, snapshot])
  const ids = useMemo(() => rows.filter(row => row.result).map(row => row.id), [rows])
  const entry = selected ?? ids[0]
  const column = nav.target?.kind === 'stream' ? nav.target.column ?? 'tag' : 'tag'
  const { focus, pair } = nav
  const options = useMemo(() => comparisonOptions(snapshot, nav.scope, selected), [snapshot, nav.scope, selected])
  const comparing = !!pair
  useLayoutEffect(() => {
    if (grid.current) return followGridResize(grid.current)
  }, [comparing])
  useLayoutEffect(() => {
    if (grid.current && page.current) {
      grid.current.scrollTop = grid.current.scrollLeft = page.current.scrollTop = 0
    }
  }, [nav.scope, nav.resultId])
  useLayoutEffect(() => {
    if (grid.current) grid.current.scrollLeft = 0
  }, [nav.tab])
  useLayoutEffect(() => {
    const box = grid.current
    if (!box || !page.current || !focus) return
    const cell = box.querySelector<HTMLElement>('[data-column][tabindex="0"]')
    if (focus.at === 'table') {
      if (focus.restore && cell) return restoreTable(page.current, box, cell, focus.restore)
      const destination = cell ?? box
      destination.focus({ preventScroll: true })
      page.current.scrollTop = 0
    }
    if (cell && (focus.at === 'table' || (selected && (focus.at === 'diagram' || focus.at === 'card')))) {
      revealCell(box, cell)
    }
  }, [focus])

  function locate({ id, column }: Cell) {
    const box = grid.current
    if (!box || !page.current) return
    go({ type: 'locate', id, position: {
      column, left: box.scrollLeft, top: box.scrollTop, pageTop: page.current.scrollTop,
    } })
  }

  function click(e: MouseEvent<HTMLTableElement>) {
    const cell = gridCell(e.target)
    if (!cell) return
    if (cell.column === 'tag') return locate(cell)
    if (!(e.target instanceof HTMLTableCellElement)) return
    const range = window.getSelection()
    if (e.detail === 1 && range?.isCollapsed) range.selectAllChildren(e.target)
    go({ type: 'cell', ...cell })
  }

  function keyDown(e: KeyboardEvent<HTMLTableElement>) {
    const from = gridCell(e.target)
    const box = grid.current
    if (e.defaultPrevented || !box || !from) return
    if (e.key === 'Enter') {
      if (!plainActivation(e.nativeEvent)) e.preventDefault()
      else if (e.target instanceof HTMLTableCellElement) {
        e.preventDefault()
        locate(from)
      }
      return
    }
    const count = Math.floor((box.clientHeight - (e.currentTarget.tHead?.offsetHeight ?? 0)) /
      (e.currentTarget.tBodies[0]?.rows[0]?.offsetHeight || 1))
    const next = moveCell(e.nativeEvent, from, ids, columns, count)
    if (!next) return
    e.preventDefault()
    const destination = findCell(box, next)
    if (!destination) return
    const selection = window.getSelection()
    selection?.removeAllRanges()
    destination.focus({ preventScroll: true })
    if (destination instanceof HTMLTableCellElement) selection?.selectAllChildren(destination)
    if (page.current) page.current.scrollTop = 0
    if (e.key === 'Home') box.scrollLeft = 0
    revealCell(box, destination)
    go({ type: 'cell', ...next })
  }

  return <div data-obstacle="bottom" className={'stream-table panel ' + nav.mode} aria-label="流股表" role="region">
    <div className="table-bar">
      <h3>流程结果</h3>
      <small className={snapshot.result ? 'badge ready' : 'badge'}>
        {snapshot.result ? (snapshot.controls.pendingDrafts ? '已应用规格 · 不含草稿' : '已应用规格') +
          (duty == null ? '' : ' · ' + duty / 1000 + ' kW') : '暂无当前结果'}
      </small>
      <div className="table-tabs" role="group" aria-label="表格内容">
        <button aria-pressed={!comparing && !mix} onClick={() => go({ type: 'tab', tab: 'values' })}>流股表</button>
        <button id="composition-tab" aria-pressed={!comparing && mix} onClick={() => go({ type: 'tab', tab: 'composition' })}>摩尔组成</button>
        <button id="compare-streams" aria-pressed={comparing} disabled={!options.initial} title={options.reason}
          onClick={() => !comparing && options.initial && go({ type: 'compare', pair: options.initial })}>
          双股对照
        </button>
      </div>
      {options.reason ? <small className="pair-blocked">{options.reason}</small> :
        !comparing && <small className="table-help" title="方向键移格，Home / End 到行首末，Page Up / Down 翻页，Enter 回图，R 返回原格">
          方向键移格 · ⌘C 复制 · Enter 回图
        </small>}
      <button title={expanded ? '收起' : '展开'} className="bare"
        onClick={() => go({ type: 'table', mode: expanded ? 'bottom' : 'expanded' })}>
        <Icon name={expanded ? 'exit' : 'focus'} />
      </button>
      <button className="bare" title="关闭流股表" aria-label="关闭流股表" onClick={() => go({ type: 'table' })}>
        <Icon name="x" />
      </button>
    </div>
    {pair ? <PairTable components={graph.components} pair={pair} focus={focus} options={options} go={go} /> :
      <div className="sheet-body" ref={page}>
        <div className="grid-scroll" ref={grid} tabIndex={-1}>
          <table role="grid" aria-readonly="true" aria-label={mix ? '流股摩尔组成' : '流股工况'}
            onKeyDown={keyDown} onCopy={copyCell} onClick={click} onDoubleClick={e => {
              const cell = gridCell(e.target)
              if (cell && cell.column !== 'tag') locate(cell)
            }}>
            <thead><tr>
              {columns.map(c => <th scope="col" key={c.key}>{c.label}</th>)}
            </tr></thead>
            <tbody key={JSON.stringify([nav.scope, nav.resultId, nav.tab])}>
              {rows.map(row => <StreamRow key={row.id} row={row} components={graph.components}
                columns={columns} route={mix ? undefined : routes.get(row.id) ?? '未连接'}
                selected={row.id === selected} stop={row.id === entry ? column : undefined} />)}
            </tbody>
          </table>
        </div>
        {expanded && <Balances graph={graph} steps={snapshot.result?.readings.steps ?? []} />}
      </div>}
  </div>
}
