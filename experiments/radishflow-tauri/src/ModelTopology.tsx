import { useLayoutEffect, useMemo, useState } from 'react'
import { retainsTopologyChoice, send } from './connection'
import type { GraphView, Snapshot, TopologyEdit, TopologyPort, TopologyPreview } from './protocol'
import { Icon } from './Icon'
import { Modal } from './Modal'
import { canOpenBinding, choosePort, portKey, wireChoice, wireOptions, type PortChoice, type WireChoice } from './topologyChoices'
import './topology.css'

type Editor = { editId: string, choice: WireChoice, hint?: string }

export function useTopology(snapshot: Snapshot, busy: boolean, show: () => void) {
  const { graph, controls: { topology } } = snapshot
  const [editor, setEditor] = useState<Editor>()
  const editId = topology?.editId
  const choice = editId && editor && (editor.editId === editId || retainsTopologyChoice(editor.editId))
    ? editor.choice : undefined
  useLayoutEffect(() => {
    if (editor && !choice) setEditor(undefined)
    else if (editor && editId && editor.editId !== editId) setEditor({ ...editor, editId })
  }, [editId, editor, choice])

  const options = useMemo(() => choice && graph ? wireOptions(graph, choice) : undefined, [choice, graph])
  function open(next: WireChoice, hint?: string) {
    if (!editId || !graph) return
    if (!choice) show()
    setEditor({ choice: next, hint, editId })
  }
  function selectStream(id = '') {
    if (!graph || (id && !graph.streams.some(s => s.id === id))) return
    open(wireChoice(graph, id))
  }
  function pick(port: TopologyPort, bound: string | null) {
    if (!graph) return
    if (bound && canOpenBinding(choice)) return selectStream(bound)
    const before = choice ?? wireChoice(graph)
    const candidate = (options ?? wireOptions(graph, before)).byKey.get(portKey(port))
    if (candidate) open(choosePort(before, candidate), candidate.reason)
  }
  function preview(edit: TopologyEdit) {
    if (!busy && editId) send({ command: 'preview_topology', payload: { editId, edit } })
  }
  function remove(kind: 'unit' | 'stream', id: string) {
    preview(kind === 'unit' ? { kind: 'delete_unit', unitId: id } : { kind: 'delete_stream', streamId: id })
  }
  function close() {
    setEditor(undefined)
  }
  return {
    choice, options, pick, open, selectStream, close, preview, remove, hint: editor?.hint, busy,
    enabled: !!editId && !!graph && !!(graph.units.length || graph.streams.length),
  }
}

export type Wiring = ReturnType<typeof useTopology>

function EndPicker({ source, ports, selected, choose }: {
  source?: boolean, ports: PortChoice[], selected: TopologyPort | null, choose: (p: PortChoice) => void
}) {
  return <label>
    <span>{source ? '来源 · 设备出口' : '去向 · 设备入口'}</span>
    <select id={source ? 'wire-source' : 'wire-sink'} value={portKey(selected)} onChange={event => {
      const option = ports.find(p => p.key === event.target.value)
      if (option) choose(option)
    }}>
      <option value="" disabled>{source ? '选择来源' : '选择去向'}</option>
      {ports.map(p => <option key={p.key} value={p.key} disabled={!!p.reason}>
        {p.label}{p.reason && '（' + p.reason + '）'}
      </option>)}
    </select>
  </label>
}

export function TopologyPanel({ graph, wire }: { graph: GraphView, wire: Wiring }) {
  const { choice, options, open, selectStream, busy, preview } = wire
  if (!choice || !options) return null
  const { source, sink, streamId, external } = choice
  const { current, edit, change } = options
  const choose = (p: PortChoice) => open(choosePort(choice, p))
  const action = !streamId ? '新建流股' : current.source && current.sink ? '改接端口' :
    current.source && !sink ? '改接来源' : '补接端口'
  const hint = wire.hint || (streamId && !change ? '选择新端口以' + action + '，或在下方断开、删除。' :
    !source ? '从图中点击出口，或从列表选择来源。' :
      !sink && !external ? '点击目标入口。没有下游时，可选择外送。' :
        external ? '流股保留来源，可随时继续连接。' : '虚线表示待确认的连接。')
  return <aside id="wire-panel" className="panel" data-obstacle="right" aria-label="连接物流">
    <h2><Icon name="link" />连接物流</h2>
    <button className="bare dismiss" id="wire-close" onClick={() => {
      wire.close()
      document.getElementById('wire-tool')?.focus()
    }} aria-label="退出连接"><Icon name="x" /></button>
    <div className="wire-body">
      <label><span>流股</span>
        <select id="wire-stream" value={streamId} onChange={e => selectStream(e.target.value)}>
          <option value="">＋ 新建物料流股</option>
          {graph.streams.map(s => <option key={s.id} value={s.id}>
            {s.tag}{s.tag !== s.id && ' · ' + s.id}
          </option>)}
        </select>
      </label>
      <EndPicker source ports={options.sources} selected={source} choose={choose} />
      <EndPicker ports={options.sinks} selected={sink} choose={choose} />
      {!current.sink && <button id="wire-export" aria-pressed={external} disabled={!source}
        onClick={() => open({ ...choice, sink: null, external: !external })}>
        <Icon name="flow" />外送 · 暂不接下游
        {external && <Icon name="check" />}
      </button>}
      <div className="wire-hint" role="status" data-warning={!!wire.hint}>{hint}</div>
      <div className="row">
        <button disabled={!change && !external} onClick={() => selectStream(streamId)}>重置</button>
        <button className="primary grow" id="wire-preview" disabled={!edit || busy}
          onClick={() => edit && preview(edit)}>预览{action}</button>
      </div>
      {streamId && <div className="wire-disconnect">
        {(current.source || current.sink) && <>
          <h3>断开原连接 <small>保留流股和已应用规格</small></h3>
          <div className="row">{(['source', 'sink', 'both'] as const).map(end =>
            <button key={end} id={'disconnect-' + end}
              disabled={busy || !(end === 'both' ? current.source && current.sink : current[end])}
              onClick={() => preview({ kind: 'disconnect', streamId, end })}>
              {{ source: '来源', sink: '去向', both: '两端' }[end]}
            </button>)}</div>
        </>}
        <button id="delete-stream" className="wire-danger" disabled={busy}
          onClick={() => wire.remove('stream', streamId)}>删除流股…</button>
      </div>}
    </div>
  </aside>
}

export function TopologyReview({ review, pending, error }: {
  review: TopologyPreview, pending: boolean, error?: string
}) {
  const { previewId, edit, summary, impact } = review
  const deleting = edit.kind === 'delete_stream' || edit.kind === 'delete_unit'
  const cancel = () => !pending && send({ command: 'cancel_topology', payload: { previewId } })
  return <Modal className="topology-review" titleId="topology-title" cancel={cancel}>
    <h2 id="topology-title"><Icon name={deleting ? 'warn' : 'link'} />
      {deleting ? '确认删除' : edit.kind === 'disconnect' ? '确认断开' : '确认连接'}
    </h2>
    <strong>{summary}</strong>
    {!!impact.length && <ul>{impact.map((line, i) => <li key={i}>{line}</li>)}</ul>}
    {error && <p role="alert">{error}</p>}
    <div className="row">
      <button id="cancel-topology" disabled={pending} onClick={cancel}>取消</button>
      <button id="confirm-topology" disabled={pending} className={deleting ? 'wire-danger' : 'primary'}
        onClick={() => send({ command: 'confirm_topology', payload: { previewId } })}>
        {deleting ? '确认删除' : edit.kind === 'disconnect' ? '确认断开' : '确认连接'}
      </button>
    </div>
  </Modal>
}
