import { useLayoutEffect, useRef } from 'react'
import type { ComponentView } from './protocol'
import type { Action, Navigation } from './streamNavigation'
import { comparisonRows, type comparisonOptions, type Pair } from './streamComparison'
import { emptyComposition, emptyOutlet, valueText } from './streamValues'

type Props = {
  components: ComponentView[]
  options: ReturnType<typeof comparisonOptions>
  pair: Pair
  focus: Navigation['focus']
  go: (action: Action) => void
}

export function PairTable({ components, options, pair, focus, go }: Props) {
  const box = useRef<HTMLDivElement>(null)
  const { reference, other } = pair
  const a = options.choices.get(reference)!
  const b = options.choices.get(other)!
  useLayoutEffect(() => {
    const panel = box.current
    if (!panel || focus?.at !== 'compare') return
    const id = focus.id ? (focus.id === reference ? 'locate-reference' : 'locate-other') : 'compare-reference'
    document.getElementById(id)?.focus({ preventScroll: true })
    if (focus.restore) {
      panel.scrollTop = focus.restore.top
      panel.scrollLeft = focus.restore.left
    }
  }, [focus, reference])

  function change(left: string, right: string) {
    const next = options.pair(left, right)
    if (next) go({ type: 'compare', pair: next, previous: pair })
  }

  function locate(id: string) {
    const panel = box.current
    if (!panel) return
    go({ type: 'locate', id, pair, position: { top: panel.scrollTop, left: panel.scrollLeft, pageTop: 0 } })
  }

  function picker(left: boolean) {
    const side = left ? 'reference' : 'other'
    const title = left ? '基准股' : '对比股'
    const row = left ? a : b
    return <div className="pair-picker">
      <label htmlFor={'compare-' + side}>{title}</label>
      <select id={'compare-' + side} title={row.label} value={row.id}
        onChange={e => left ? change(e.target.value, other) : change(reference, e.target.value)}>
        {[...options.choices.values()].map(c =>
          <option key={c.id} value={c.id} disabled={c.id === (left ? other : reference)}>{c.label}</option>)}
      </select>
      <button id={'locate-' + side} onClick={() => locate(row.id)} aria-label={title + '回图'}>回图</button>
      <small title={row.route}>{emptyOutlet(row.result) && emptyComposition + ' · '}{row.route}</small>
    </div>
  }

  return <div className="pair-table">
    <div className="pair-controls">
      {picker(true)}
      <button id="swap-streams" aria-label="交换基准股和对比股" onClick={() => change(other, reference)}>⇄ 交换</button>
      {picker(false)}
    </div>
    <div className="grid-scroll" ref={box} tabIndex={0} role="region" aria-label="对照读数">
      <table aria-label="同次双流股对照">
        <thead><tr>
          <th scope="col">属性与单位</th><th scope="col">基准股</th><th scope="col">对比股</th>
          <th scope="col">差值 · 对比股 − 基准股</th>
        </tr></thead>
        <tbody>{comparisonRows(components, a.result, b.result).map(row =>
          <tr key={row.key} data-property={row.key}>
            <th scope="row">{row.label}</th>
            {row.values.map((x, i) => <td key={i} title={x?.toString()}>{valueText(x)}</td>)}
          </tr>)}</tbody>
      </table>
    </div>
    <small>组成差值以百分点计 · — 表示缺值或无定义，不参与相减 · 回图后按 R 返回对照</small>
  </div>
}
