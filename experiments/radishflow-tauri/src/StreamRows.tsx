import { memo } from 'react'
import { Icon } from './Icon'
import type { ComponentView } from './protocol'
import type { streamColumns } from './streamGrid'
import { composition, emptyComposition, emptyOutlet, properties, type streamRows, valueText } from './streamValues'

type Props = {
  row: ReturnType<typeof streamRows>[number]
  columns: ReturnType<typeof streamColumns>
  components: ComponentView[]
  route?: string
  selected: boolean
  stop?: string
}

// Moving the cursor only changes the previous and next rows. All grid input
// is handled by the table so rows don't receive new callbacks on every key.
export const StreamRow = memo(function StreamRow({ row, columns, components, route, selected, stop }: Props) {
  const { tag, id, name, result } = row
  const empty = route === undefined && emptyOutlet(result)
  const numbers = route === undefined ? composition(components, result) : properties(result)
  const offset = columns.length - numbers.length
  function index(key: string) {
    return result ? (key === stop ? 0 : -1) : undefined
  }
  return <tr data-row={id} aria-selected={selected}>
    <td><div className="stream-tag">
      <button disabled={!result} data-column="tag" tabIndex={index('tag')} aria-label={tag + ' 回图'}>{tag}</button>
      <button disabled={!result} tabIndex={-1} aria-label={'定位 ' + tag} title={'定位 ' + tag}>
        <Icon name="fit" />
      </button>
    </div></td>
    {columns.slice(1).map(({ key, label }, i) => {
      const numeric = i + 1 >= offset
      const number = numbers[i + 1 - offset]
      const text = empty && key === 'total' ? emptyComposition :
        numeric ? valueText(number) : key === 'name' ? name : route
      return <td key={key} tabIndex={index(key)} data-column={key} data-number={numeric || undefined}
        className={key === 'totalMolarFlowMolS' ? 'flow-value' : undefined}
        aria-label={tag + ' · ' + label + ' · ' + (empty && numeric ? emptyComposition : text === '—' ? '暂无数据' : text)}
        title={empty && numeric ? emptyComposition : numeric ? number?.toString() : text}>{text}</td>
    })}
  </tr>
})
