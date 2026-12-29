import { useLayoutEffect, useRef, type ClipboardEvent } from 'react'
import type { GraphView, Snapshot, StepView } from './protocol'
import { reading, type Action, type Navigation, type Position } from './streamNavigation'
import { composition, properties, propertiesLabels, valueText } from './streamValues'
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
function copyCell(e: ClipboardEvent<HTMLTableCellElement>) {
  if (!window.getSelection()?.isCollapsed) return
  e.clipboardData.setData('text/plain', e.currentTarget.textContent ?? '')
  e.preventDefault()
}

function restoreTable(page: HTMLElement, grid: HTMLElement, tag: HTMLElement, position: Position) {
  const restore = () => {
    page.scrollTop = position.pageTop
    grid.scrollTop = position.top
    grid.scrollLeft = position.left
  }
  restore()
  tag.focus({ preventScroll: true })

  // WebKit can reveal a partly visible tag after an accessibility press.
  // Correct that single frame only while this return still owns the focus.
  const input = new AbortController()
  const frame = requestAnimationFrame(() => {
    input.abort()
    if (document.activeElement === tag) restore()
  })
  const cancel = () => {
    input.abort()
    cancelAnimationFrame(frame)
  }
  for (const event of ['wheel', 'pointerdown', 'keydown', 'focusout']) {
    page.addEventListener(event, cancel, { capture: true, passive: true, signal: input.signal })
  }
  return cancel
}

export function StreamTable({ graph, snapshot, nav, go }: Props) {
  const grid = useRef<HTMLDivElement>(null)
  const page = useRef<HTMLDivElement>(null)
  const expanded = nav.mode === 'expanded'
  const selected = nav.target?.kind === 'stream' ? nav.target.id : null
  const mix = nav.tab === 'composition'
  const headers = mix ? [...graph.components.map(c => c.id + ' (mol%)'), '合计 (mol%)'] : propertiesLabels
  const rows = [...graph.streams].sort((a, b) => a.tag.localeCompare(b.tag))
  const { focus } = nav
  useLayoutEffect(() => {
    const box = grid.current
    if (!box || !page.current || !focus) return
    const tag = box.querySelector<HTMLButtonElement>('tr[aria-selected=true] button')
    if (focus.at === 'table') {
      if (focus.restore && tag) return restoreTable(page.current, box, tag, focus.restore)
      const destination = tag ?? box
      destination.focus({ preventScroll: true })
    }
    if ((focus.at === 'diagram' || focus.at === 'table' || focus.at === 'card') && tag) {
      tag.scrollIntoView({ block: 'nearest', inline: 'nearest' })
    }
  }, [focus])

  function locate(id: string) {
    const box = grid.current
    if (!box || !page.current) return
    go({ type: 'locate', id, position: {
      left: box.scrollLeft, top: box.scrollTop, pageTop: page.current.scrollTop,
    } })
  }

  return <div data-obstacle="bottom" className={'stream-table panel ' + nav.mode} aria-label="流股表" role="region">
    <div className="table-bar">
      <h3>流股表</h3>
      <div className="table-tabs" role="group" aria-label="表格内容">
        <button aria-pressed={!mix} onClick={() => go({ type: 'tab', tab: 'values' })}>工况</button>
        <button aria-pressed={mix} onClick={() => go({ type: 'tab', tab: 'composition' })}>摩尔组成</button>
      </div>
      <small>{snapshot.result ? '已应用规格' : '暂无当前结果'}</small>
      <div className="grow" />
      <button onClick={() => go({ type: 'table', mode: expanded ? 'bottom' : 'expanded' })}>
        {expanded ? '收起' : '展开'}</button>
      <button aria-label="关闭流股表" onClick={() => go({ type: 'table' })}>关闭</button>
    </div>
    <div className="sheet-body" ref={page}>
      <div className="grid-scroll" ref={grid} tabIndex={-1}>
        <table aria-label={mix ? '流股摩尔组成' : '流股工况'}>
          <thead><tr><th>位号</th>{headers.map(h => <th key={h}>{h}</th>)}<th>名称</th><th>流程图</th></tr></thead>
          <tbody key={nav.resultId}>{rows.map(({ id, tag, name }) => {
            const r = reading(snapshot, id)
            const numbers = mix ? composition(graph.components, r) : properties(r)
            return <tr key={id} data-row={id} aria-selected={id === selected}
              onClick={r ? () => go({ type: 'cell', id }) : undefined}
              onDoubleClick={r ? () => locate(id) : undefined}>
              <td><button disabled={!r} onClick={e => { e.stopPropagation(); locate(id) }}
                aria-label={tag + ' 回图'}>{tag}</button></td>
              {numbers.map((x, i) => <td key={headers[i]} title={x?.toString()} tabIndex={r ? 0 : undefined}
                onCopy={copyCell} onClick={e => {
                  // Select plain text for the native Edit menu as well as the keyboard.
                  const range = window.getSelection()
                  if (r && e.detail === 1 && range?.isCollapsed) range.selectAllChildren(e.currentTarget)
                }} onKeyDown={e => {
                  if (r && e.key === 'Enter' && !e.nativeEvent.isComposing) locate(id)
                }}>{valueText(x)}</td>)}
              <td>{name}</td>
              <td><button disabled={!r} aria-label={'定位 ' + tag}
                onClick={e => { e.stopPropagation(); locate(id) }}>定位</button></td>
            </tr>
          })}</tbody>
        </table>
      </div>
      {expanded && <Balances graph={graph} steps={snapshot.result?.readings.steps ?? []} />}
    </div>
    <div className="table-help">单击数值选行，⌘C 复制。点位号、双击行或在数值格按 Enter 回图。回图后按 Enter 查看详情。</div>
  </div>
}
