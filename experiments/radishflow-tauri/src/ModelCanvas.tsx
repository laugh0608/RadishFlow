import { useMemo } from 'react'
import { beginCanvasDrag, send } from './connection'
import { DiagramViewport } from './DiagramViewport'
import { unitLabel } from './diagramObjects'
import { Icon } from './Icon'
import { plainActivation } from './workbenchKeys'
import { ModelLibrary } from './ModelLibrary'
import { gestures, Materials, UnitSymbol } from './ModelSymbols'
import { connectionPreview, modelScene } from './modelGeometry'
import { canOpenBinding, endpointName, portKey, streamLabel } from './topologyChoices'
import { useModelInteraction } from './modelInteraction'
import type { DiagramProps } from './ProcessDiagram'
import type { CanvasLayout, CanvasPoint, GraphView } from './protocol'
import './model.css'

type Props = DiagramProps & { layout: CanvasLayout, graph: GraphView }
type Scene = ReturnType<typeof modelScene>

function translate({ x, y }: CanvasPoint) {
  return 'translate(' + x + ' ' + y + ')'
}

function shortTag(tag: string) {
  const chars = Array.from(tag)
  return chars.length < 12 ? tag : chars.slice(0, 4).join('') + '…' + chars.slice(-6).join('')
}

function Glyph({ kind }: { kind: string }) {
  return <g transform={kind === 'flash_drum' ? 'scale(.6)' : undefined}><UnitSymbol kind={kind} /></g>
}

function ModelUnit({ node, props, moving }: { node: Scene['nodes'][number], props: Props, moving: boolean }) {
  const { unit, position, ports } = node
  const { kind, tag, id } = unit
  const drum = kind === 'flash_drum'
  const label = tag + ' · ' + unitLabel(kind)
  const streams = props.graph.streams
  const wire = props.wire
  const wiring = !!wire?.choice
  return <g transform={translate(position)} role={wiring ? "group" : "button"} tabIndex={wiring ? -1 : 0}
    className="pfd-target model-unit"
    data-pfd-unit={id} data-unit-kind={kind} data-x={position.x} data-y={position.y} data-moving={moving}
    aria-label={label} aria-pressed={wiring ? undefined : props.activeUnit === id}
    {...wiring ? {} : gestures(() => props.onPick({ kind: 'unit', id }), () => props.onUnit(id))}>
    <title>{label} · {wiring ? '选择物料端口' : '拖动或用方向键移动，双击或按回车查看属性'}</title>
    <rect x="-72" y={drum ? -90 : -58} width="144" height={drum ? 180 : 116} rx="14"
      className="pfd-glow" fill="#ddf5ec" stroke="#59b298" strokeWidth="1.5" />
    <Glyph kind={kind} />
    {ports.map(({ port, anchor, stem }) => {
      const inlet = port.direction === 'inlet'
      const color = inlet ? '#537381' : port.name === 'vapor' ? '#1978bf' : '#008474'
      const stream = port.streamId && streams.find(s => s.id === port.streamId)
      const target = { unitId: id, port: port.name }
      const option = wire?.options?.byKey.get(portKey(target))
      const opensStream = stream && canOpenBinding(wire?.choice)
      const blocked = !opensStream && !!option?.reason
      const stroke = option?.selected ? '#007a67' : blocked ? '#94a4a8' : color
      const text = tag + ' · ' + endpointName(port.name) + ' · ' + (stream ? stream.tag : '未连接')
      const action = !wire?.enabled ? '请先完成当前编辑' : opensStream ? '查看此流股' : option?.reason || '编辑连接'
      const pick = () => { if (!props.panMode && wire?.enabled) wire.pick(target, port.streamId) }
      return <g key={port.direction + ':' + port.name} data-port={port.name} data-direction={port.direction}
        data-port-stream={port.streamId ?? ''} data-chosen={option?.selected} data-blocked={blocked}
        tabIndex={!props.panMode && wire?.enabled ? 0 : -1} role="button" aria-label={text + ' · ' + action}
        aria-disabled={!wire?.enabled || blocked} stroke={stroke} strokeWidth="2" fill="none"
        onClick={event => { event.stopPropagation(); if (event.detail <= 1) pick() }}
        onDoubleClick={event => event.stopPropagation()}
        onContextMenu={event => { event.preventDefault(); event.stopPropagation(); pick() }}
        onKeyDown={event => {
          if (event.key !== 'Enter' && event.key !== ' ') return
          event.stopPropagation()
          event.preventDefault()
          if (plainActivation(event.nativeEvent)) pick()
        }}
        onKeyUp={event => { if (event.key === ' ') event.stopPropagation() }}>
        <title>{text} · {action}</title>
        <path d={stem} pointerEvents="none" />
        <circle className="wire-hit" cx={anchor.x} cy={anchor.y} r="12" stroke="transparent" fill="transparent" />
        <circle cx={anchor.x} cy={anchor.y} r={wiring ? 6 : 4.5} fill={stream || option?.selected ? stroke : '#fff'} />
      </g>
    })}
    <g textAnchor="middle" className="pfd-halo" transform={drum ? 'translate(-60 48)' : 'translate(0 60)'}>
      <text className="pfd-unit-tag" fill="#172f38">{shortTag(tag)}</text>
      <text className="pfd-caption" fill="#536b74" y="21">{unitLabel(kind)}</text>
    </g>
  </g>
}

function ModelStream({ stream, props }: { stream: Scene['streams'][number], props: Props }) {
  const { object, line, label, status } = stream
  const selected = props.activeStream === object.id
  const pick = () => props.wire?.choice ? props.wire.selectStream(object.id) : props.onPick(object)
  const edit = () => props.wire?.enabled ? props.wire.selectStream(object.id) : pick()
  const reading = props.snapshot.result?.readings.streams.some(r => r.id === object.id)
  const title = object.tag + ' · ' + (status || object.label)
  return <g className="pfd-target" data-pfd-stream={object.id} role="button" tabIndex={0} aria-label={title}
    data-status={status} data-editing={props.wire?.choice?.streamId === object.id}
    aria-pressed={selected} fill="#476673" {...gestures(pick, reading ? () => props.onStreamDetails(object.id) : edit)}>
    <title>{title}</title>
    {line && <>
      <path className="pfd-glow" d={line.path} fill="none" stroke="#afdbd5" strokeWidth="11" />
      <path className="pfd-line" d={line.path} fill="none" stroke="#476673" strokeWidth="2" />
      <path transform={translate(line.to)} d="M-6 0l-10 -5v10Z" />
      {status && <text className="pfd-halo pfd-caption" textAnchor="middle" x={line.label.x}
        y={line.from.y + 19} fill={status === '外送' ? '#007a67' : '#a95018'}>{status}</text>}
      <path className="pfd-hit" d={line.path} fill="none" stroke="transparent" strokeWidth="20" />
    </>}
    <g transform={translate(label)} textAnchor="middle">
      <rect className="pfd-mark" x={line ? -54 : -78} y={line ? -14 : -26}
        width={line ? 108 : 156} height={line ? 28 : 52} rx="8" fill="#fff" stroke="#cadcdd" />
      <text className="pfd-tag" y={line ? 5 : -3}>{shortTag(streamLabel(object.tag))}</text>
      {!line && <text y="16" className="pfd-caption">{object.label}</text>}
    </g>
  </g>
}

export function ModelCanvas(props: Props) {
  const { layout, graph, expanded, activeUnit, activeStream, focusRequest, panMode, clear, onFocusMode } = props
  const { root, projection, preview, library, moving, handlers, choose, cancel, locked } = useModelInteraction(props)
  const scene = useMemo(() => modelScene(graph, layout.positions, moving), [graph, layout.positions, moving])
  const proposed = connectionPreview(scene.nodes, props.wire?.options?.edit)
  const { editId } = layout
  const empty = !scene.nodes.length && !scene.streams.length

  return <div ref={root} className="model-surface" data-placing={!!preview} data-wiring={!!props.wire?.choice} {...handlers}>
    <DiagramViewport expanded={expanded} active={activeUnit ?? activeStream}
      focusRequest={focusRequest} clear={clear} panMode={panMode} onFocusMode={onFocusMode}
      quick={preview || moving || library ? undefined : props.quick}
      model={{
        projection, bounds: scene.bounds, saved: layout.viewport, locked, beginDrag: beginCanvasDrag,
        change: viewport => !!editId && send({ command: 'set_viewport', payload: { editId, viewport } }),
      }}>
      {() => <>
        <title id="pfd-title">流程图 · {scene.nodes.length} 台设备，{scene.streams.length} 条流股</title>
        <desc id="pfd-description">
          按 L 或点击端口连接物流，选中流股可编辑连接。双击空白处或在画布按 Shift+F10 添加设备。拖动设备或用方向键微移，按住 Shift 每次移动十格。
          单击选择，双击或回车打开属性。拖动空白处平移，滚轮缩放，按 0 适配全图。
        </desc>
        <Materials />
        {scene.streams.map(stream => <ModelStream key={stream.object.id} stream={stream} props={props} />)}
        {proposed && <path data-wire-preview="" d={proposed.path} fill="none" stroke="#007a67"
          strokeDasharray="7 5" strokeWidth="3.5" pointerEvents="none" />}
        {scene.nodes.map(node => <ModelUnit key={node.unit.id} node={node} props={props}
          moving={moving?.unitId === node.unit.id} />)}
        {preview && <g data-model-preview={preview.kind} transform={translate(preview.point)}
          pointerEvents="none" opacity=".76" aria-hidden="true">
          <rect x="-72" y="-80" width="144" height="160" rx="14"
            fill="#e1f4ed" stroke="#007a67" strokeWidth="2" strokeDasharray="6 4" />
          <Glyph kind={preview.kind} />
        </g>}
      </>}
    </DiagramViewport>
    {empty && !expanded && !preview && !library && <div className="overview-empty">
      <h2><Icon name="flow" />空白流程 <small>待补全</small></h2>
      <p>双击画布或选择「添加设备」，放置第一台设备。</p>
      <p>按 Shift+F10 打开设备库，按回车预览和放置。</p>
      <p>也可先点左下角 PR76，选择内置物性包和工程组分。</p>
    </div>}
    {library && <ModelLibrary choose={choose} cancel={cancel} />}
    {preview && <div className="model-tip float" role="status">
      <strong>{unitLabel(preview.kind)}</strong>
      单击或按回车放置　方向键微移　Esc 取消
    </div>}
  </div>
}
