import { useLayoutEffect, useRef, useState } from 'react'
import { unitLabel } from './diagramObjects'
import { Icon } from './Icon'
import { Modal } from './Modal'
import { UnitSymbol } from './ModelSymbols'
import type { ModelKind } from './protocol'

const equipment: { kind: ModelKind, name: string, ports: string }[] = [
  { kind: 'feed', name: 'Feed', ports: '出口' },
  { kind: 'heater', name: 'Heater', ports: '入口 · 出口' },
  { kind: 'valve', name: 'Valve', ports: '入口 · 出口' },
  { kind: 'flash_drum', name: 'Flash drum', ports: '入口 · 气相 · 液相' },
]

export function ModelLibrary({ choose, cancel }: { choose: (kind: ModelKind) => void, cancel: () => void }) {
  const input = useRef<HTMLInputElement>(null)
  const [query, setQuery] = useState('')
  const [index, setIndex] = useState(0)
  const matches = equipment.filter(item =>
    [item.name, unitLabel(item.kind), item.kind].some(label => label.toLowerCase().includes(query.trim().toLowerCase())))
  useLayoutEffect(() => { input.current?.focus() }, [])

  return <Modal className="model-library" titleId="model-title" cancel={cancel}>
    <div className="row">
      <h2 id="model-title" className="grow"><Icon name="add" />添加设备</h2>
      <button className="bare" aria-label="取消添加" onClick={cancel}><Icon name="x" /></button>
    </div>
    <input ref={input} id="model-search" autoComplete="off" value={query} aria-label="搜索设备"
      placeholder="搜索设备名称，例如 加热器、Heater" role="combobox" aria-expanded="true"
      aria-controls="model-options" aria-activedescendant={matches[index]?.kind && 'option-' + matches[index].kind}
      onChange={e => { setIndex(0); setQuery(e.target.value) }}
      onKeyDown={e => {
        if (e.nativeEvent.isComposing || e.keyCode === 229 || e.ctrlKey || e.metaKey || e.altKey) return
        if (e.key === 'Escape') { e.preventDefault(); cancel(); return }
        if (!matches.length) return
        if (e.key === 'Enter') {
          e.preventDefault()
          if (!e.repeat) choose(matches[index].kind)
        } else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
          e.preventDefault()
          const step = e.key === 'ArrowDown' ? 1 : -1
          setIndex((index + step + matches.length) % matches.length)
        }
      }} />
    <div id="model-options" role="listbox" aria-label="设备类型">
      {matches.map(({ kind, name, ports }, i) =>
        <button key={kind} id={'option-' + kind} data-add-kind={kind} role="option"
          aria-selected={i === index} tabIndex={-1} onClick={() => choose(kind)}>
          <svg aria-hidden="true" viewBox={kind === 'flash_drum' ? '-128 -128 256 256' : '-66 -66 132 132'}>
            <UnitSymbol kind={kind} />
          </svg>
          <span className="grow">{unitLabel(kind)}<small>{name}</small></span>
          <small>{ports}</small>
        </button>)}
    </div>
    {!matches.length && <p role="status">没有匹配的设备，请尝试其他名称。</p>}
    <small>↑ ↓ 选择设备　↵ 预览放置　Esc 取消</small>
  </Modal>
}
