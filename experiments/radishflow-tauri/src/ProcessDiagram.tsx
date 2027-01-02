import { useLayoutEffect, useRef, type ReactNode } from 'react'
import type { Navigation } from './streamNavigation'
import type { FieldKey, GraphView, Snapshot, StreamResult, StreamView, UnitView } from './protocol'
import { DiagramViewport, useDrawingArea } from './DiagramViewport'
import { sampleDrawing, type ObjectRef } from './diagramObjects'
import { overviewRows } from './diagramOverview'
import { valueText } from './streamValues.ts'
import { Icon } from './Icon'
import { gestures, Materials, UnitSymbol } from './ModelSymbols'
import { ModelCanvas } from './ModelCanvas'
import type { Wiring } from './ModelTopology'
import './diagram.css'

const ink = '#172f38'
const pipe = '#476673'
const gas = '#1978bf'
const liquid = '#008a78'

type PickObject = (object: ObjectRef) => void

type UnitSelection = {
  activeUnit?: string
  onUnit: (id: string) => void
}

type DeviceProps = UnitSelection & {
  id: string
  onPick: PickObject
  scale: number
  field: FieldKey
  label: string
  children: ReactNode
}

function EditableDevice({ id, field, label, activeUnit, onUnit, onPick, children, scale }: DeviceProps) {
  const heater = field === 'heaterDuty'
  return (
    <g className="pfd-target" role="button" tabIndex={0} aria-label={label}
      aria-pressed={activeUnit === id} data-pfd-unit={id} data-field={field}
      transform={`translate(${heater ? 336 : 60} 0) scale(${scale})`}
      {...gestures(() => onPick({ kind: 'unit', id }), () => onUnit(id))}>
      <title>{label}</title>
      {heater ? <g className="pfd-glow">
        <circle r="62" fill="#ffe8ce" fillOpacity=".54" stroke="#eda066" strokeWidth="1.2" strokeDasharray="4 4" />
        <circle r="54" fill="none" stroke="#f5c799" strokeWidth="1.5" />
      </g> : <DeviceGlow />}
      <rect x="-65" y="-58" width="130" height="112" fill="transparent" />
      {children}
    </g>
  )
}

function DeviceGlow({ flash }: { flash?: boolean }) {
  return <rect className="pfd-glow" rx="13" fill="#e1f6ee" stroke="#54b6a2" strokeWidth="1.5"
    x={flash ? -63 : -65} y={flash ? -119 : -58} width={flash ? 124 : 130} height={flash ? 244 : 112} />
}

type Stream = { id: string; tag: string; reading: StreamResult | undefined }

type StreamSelection = {
  activeStream: string | null
  onPick: PickObject
  onStreamDetails: (id: string) => void
}

export type DiagramProps = UnitSelection & StreamSelection & {
  addRequest?: number
  wire?: Wiring
  pending?: boolean
  quick?: ReactNode
  clear: () => void
  snapshot: Snapshot
  expanded: boolean
  panMode?: boolean
  focusRequest?: Navigation['focus']
  onFocusMode?: () => void
}

function temperature(s: Stream) {
  return `${s.reading?.temperatureK.toFixed(2) ?? '—'} K`
}

function pressure(s: Stream) {
  return `${s.reading ? (s.reading.pressurePa / 1000).toFixed(0) : '—'} kPa`
}

function readingText(s: Stream) {
  return s.reading
    ? `${temperature(s)}，${pressure(s)}，${valueText(s.reading.totalMolarFlowMolS, 4)} mol/s`
    : '暂无当前结果'
}

function describe(s: Stream) {
  return `${s.tag} ${readingText(s)}`
}

function StreamTarget({ stream, selection, children }: {
  stream: Stream; selection: StreamSelection; children: ReactNode
}) {
  const { id, reading } = stream
  const { activeStream, onPick, onStreamDetails } = selection
  // A connector and its product symbol share a single keyboard stop.
  return (
    <g className="pfd-target" role="button" data-pfd-stream={id}
      aria-label={describe(stream)} aria-pressed={activeStream === id}
      aria-disabled={!reading} tabIndex={reading ? 0 : activeStream === id ? -1 : undefined}
      {...reading && gestures(() => onPick({ kind: 'stream', id }), () => onStreamDetails(id))}>
      <title>{stream.tag + ' · ' + (reading ? '单击选择，双击或按回车查看详情' : '暂无当前结果')}</title>
      {children}
    </g>
  )
}

function Link({ path, color, x, y = 0 }: { path: string, color: string, x: number, y?: number }) {
  return <>
    <path className="pfd-glow" d={path} fill="none" stroke={color} strokeOpacity=".21" strokeWidth="12" />
    <path className="pfd-line" d={path} fill="none" stroke={color} strokeWidth="2.5" />
    <path d={`M${x} ${y}l-11 -5.5v11Z`} fill={color} />
    <path className="pfd-hit" d={path} fill="none" stroke="transparent" strokeWidth="26" />
  </>
}

function Pipe({ stream, from, to }: { stream: Stream; from: number; to: number }) {
  return (
    <g fill={pipe} textAnchor="middle">
      <Link path={`M${from} 0H${to}`} color={pipe} x={to} />
      <g transform={`translate(${(from + to) / 2} -54)`}>
        <rect className="pfd-mark" x="-56" y="-17" rx="7" width="112" height="62" fill="transparent" />
        <text className="pfd-halo pfd-tag">{stream.tag}</text>
        <text className="pfd-halo pfd-value" y="21">{temperature(stream)}</text>
        <text className="pfd-halo pfd-value" y="40">{pressure(stream)}</text>
      </g>
    </g>
  )
}

function Product({ stream, vapor, scale, zoom }: {
  stream: Stream; vapor: boolean; scale: number; zoom: number
}) {
  const color = vapor ? gas : liquid
  const label = vapor ? '气相' : '液相'
  const y = vapor ? -165 : 165
  const route = `M926 ${(vapor ? -107 : 109) * scale}V${vapor ? -152 : 152}Q926 ${y} 939 ${y}H1210`
  const badge = Math.max(1, Math.min(1.27, 1 / zoom))
  const x = 1081 + 22 * (badge - 1) / .27
  return (
    <g>
      <Link path={route} color={color} x={1210} y={y} />
      <g transform={`translate(${1210 + 40 * scale} ${y}) scale(${scale})`} data-pfd-product={stream.id}>
        {stream.reading && <title>{`查看 ${stream.tag} ${label}产品详情`}</title>}
        <rect className="pfd-glow" x="-47" y="-34" width="94" height="68" rx="12"
          fill={color} fillOpacity=".14" stroke={color} />
        <rect x="-42" y="-29" width="84" height="87" fill="transparent" />
        <g stroke={color} filter="url(#pfd-depth)">
          <path d="M-40 -26H9L40 0 9 26H-40Z" fill={vapor ? '#e1f2ff' : '#dcf5ef'} strokeWidth="2.4" />
          <path d="M-39 -24H8L36 0" fill="none" stroke="white" strokeWidth="2" />
          <path d="M-21 0H3M-6 -9L3 0 -6 9M12 -11V11" fill="none" strokeWidth="3.3" />
        </g>
        <text className="pfd-halo pfd-caption" y="51" fill={color} textAnchor="middle" fontWeight="600">产品</text>
      </g>
      <g transform={`translate(${x} ${y - 62 * badge}) scale(${badge})`}>
        <rect className="pfd-mark" x="-82" y="-29" width="156" height="83" rx="11" fill="white" stroke="#d6e3e4" />
        <circle cx="-66" cy="-10" r="4" fill={color} />
        <text x="-56" y="-5" fill={color} fontSize="13" fontWeight="640">{stream.tag} · {label}</text>
        <text data-pfd-flow={stream.id} x="-70" y="20" fill={ink} fontSize="17" fontWeight="650">
          {valueText(stream.reading?.totalMolarFlowMolS, 4)}
          <tspan fontSize="12" fontWeight="450" fill="#516c76"> mol/s</tspan>
        </text>
        <text x="-70" y="40" fill="#516c76" fontSize="12">{temperature(stream)} · {pressure(stream)}</text>
      </g>
    </g>
  )
}

function UnitTarget({ unit, name, active, onPick, onOpen, scale }: {
  unit: UnitView, name: string, active?: string, onPick: PickObject, onOpen: () => void, scale: number
}) {
  const flash = unit.kind === 'flash_drum'
  const label = `选择 ${unit.tag} ${name}`
  return <g className="pfd-target" role="button" tabIndex={0} data-pfd-unit={unit.id}
    transform={`translate(${flash ? 926 : 636} 0) scale(${scale})`}
    aria-label={label} aria-pressed={active === unit.id}
    {...gestures(() => onPick({ kind: 'unit', id: unit.id }), onOpen)}>
    <title>{label}</title>
    <DeviceGlow flash={flash} />
    <UnitSymbol kind={unit.kind} />
    <Caption unit={unit} name={name} y={flash ? 0 : 63} flash={flash} />
  </g>
}

function Caption({ unit, name, y, flash }: { unit: UnitView; name: string; y: number; flash?: boolean }) {
  return (
    <g className="pfd-halo" transform={`translate(${flash ? 74 : 0} ${y})`} textAnchor={flash ? 'start' : 'middle'}>
      <text className="pfd-unit-tag" fill={ink}>{unit.tag}</text>
      <text className="pfd-caption" fill="#556e75" y="23">{name}</text>
    </g>
  )
}

// Older, non-authoring cases without a drawing still have a searchable overview.
function DiagramOverview({
  snapshot, graph, expanded, quick, clear, focusRequest, onFocusMode,
  activeUnit, activeStream, onPick, onUnit, onStreamDetails,
}: DiagramProps & { graph: GraphView }) {
  const canvas = useRef<HTMLDivElement>(null)
  const { area, surface } = useDrawingArea(canvas, expanded, focusRequest)
  useLayoutEffect(() => {
    if (focusRequest?.at === 'pick') return
    canvas.current?.querySelector('[aria-pressed=true]')?.scrollIntoView({ block: 'nearest' })
  }, [expanded, activeUnit, activeStream, focusRequest, area])

  if (expanded) return null
  const rows = overviewRows(graph, snapshot.result)
  return <>
    <div ref={canvas} className="canvas" onClick={e => {
      if (!(e.target as Element).closest('button')) clear()
    }}>
      <div className="process-diagram pfd-overview" role="group" aria-label="流程对象与连接" tabIndex={0}
        style={{ ...area, left: area.left - surface.left, top: area.top - surface.top }}>
        <div className="overview-header">
          <h2>流程概览 <small>设备 {graph.units.length} · 流股 {graph.streams.length}</small></h2>
          {quick && <div className="quick float" role="group" aria-label="对象快捷操作">{quick}</div>}
        </div>
        {rows.length ? <div className="overview-grid">
          {rows.map(({ object, links, reading }) => {
            const { kind, id, tag, label, name, attachment } = object
            const unit = kind === 'unit'
            const pick = () => onPick({ kind, id, attachment })
            const open = unit ? () => onUnit(id) : reading ? () => onStreamDetails(id) : pick
            return <button key={kind + ':' + id} className="overview-object"
              data-pfd-unit={unit ? id : undefined} data-pfd-stream={unit ? undefined : id}
              aria-pressed={(unit ? activeUnit : activeStream) === id}
              title={unit || reading ? '单击选择，双击或按回车查看详情' : '选择流股，暂无当前结果'}
              {...gestures(pick, open)}>
              <span className="overview-title">
                <Icon name={unit ? 'box' : 'flow'} /><strong>{tag}</strong><small>{label}</small>
              </span>
              <small>{name && name !== tag && name !== label && name + ' · '}{id}</small>
              {links.map((line, i) => <span key={i}>{line}</span>)}
              {!unit && <small>{readingText({ id, tag, reading })}</small>}
            </button>
          })}
        </div> : <p className="overview-empty">当前流程图还没有设备或流股</p>}
      </div>
    </div>
    {onFocusMode && <div className="pfd-zoom">
      <button title="专注模式 (F)" aria-label="专注模式" onClick={onFocusMode}><Icon name="focus" /></button>
    </div>}
  </>
}

export function ProcessDiagram(props: DiagramProps) {
  const { snapshot, expanded, onUnit, activeUnit, panMode, focusRequest, onFocusMode, quick, clear, ...selection } = props
  const { graph, result } = snapshot
  if (!graph) return null
  const layout = snapshot.controls.layout
  if (snapshot.library?.active?.authoring && layout) return <ModelCanvas {...props} graph={graph} layout={layout} />
  const drawing = sampleDrawing(graph)
  if (!drawing) return <DiagramOverview {...props} graph={graph} />
  const { feed, heater, valve, flash } = drawing
  const withReading = (s: StreamView): Stream => ({
    id: s.id, tag: s.tag, reading: result?.readings.streams.find(r => r.id === s.id),
  })
  const feedLabel = snapshot.drafts.some(d => d.feed?.unitId === feed.id) ? '进料规格' : '进料温度'
  const inlet = withReading(drawing.inlet)
  const heated = withReading(drawing.heated)
  const throttled = withReading(drawing.throttled)
  const vapor = withReading(drawing.vapor)
  const liquidOut = withReading(drawing.liquid)
  const duty = heater.heatDutyW == null ? '—' : heater.heatDutyW / 1000
  const dutyWidth = Math.max(92, 48 + String(duty).length * 10)
  const title = `${feed.tag} 进料、${heater.tag} 加热、${valve.tag} 节流与 ${flash.tag} 闪蒸流程`

  return (
    <DiagramViewport expanded={expanded} active={activeUnit ?? selection.activeStream}
      panMode={panMode} focusRequest={focusRequest} onFocusMode={onFocusMode} quick={quick} clear={clear}>
      {zoom => {
        const scale = Math.max(1, Math.min(1.2, .99 / zoom))
        return <>
          <title id="pfd-title">{title}</title>
          <desc id="pfd-description">
            拖动空白处平移，按住空格可从图元拖动。滚轮缩放，按 0 适配全图。
            {heater.tag} 已应用热负荷 {duty} kW。
            {[inlet, heated, throttled, vapor, liquidOut].map(s => describe(s) + '。')}
          </desc>
          <Materials />
          <g>
            <g key={result?.resultId}>
              <StreamTarget stream={inlet} selection={selection}>
                <Pipe stream={inlet} from={60 + 40 * scale} to={336 - 53 * scale} />
              </StreamTarget>
              <StreamTarget stream={heated} selection={selection}>
                <Pipe stream={heated} from={336 + 53 * scale} to={636 - 47 * scale} />
              </StreamTarget>
              <StreamTarget stream={throttled} selection={selection}>
                <Pipe stream={throttled} from={636 + 47 * scale} to={926 - 60 * scale} />
              </StreamTarget>
              <StreamTarget stream={vapor} selection={selection}>
                <Product zoom={zoom} scale={scale} stream={vapor} vapor />
              </StreamTarget>
              <StreamTarget stream={liquidOut} selection={selection}>
                <Product zoom={zoom} scale={scale} stream={liquidOut} vapor={false} />
              </StreamTarget>
            </g>
            <EditableDevice id={feed.id} onPick={selection.onPick} field="feedTemperature" label={`编辑 ${feed.tag} ${feedLabel}`}
              scale={scale} activeUnit={activeUnit} onUnit={onUnit}>
              <UnitSymbol kind="feed" />
              <Caption unit={feed} name="原料进料" y={63} />
            </EditableDevice>
            <EditableDevice id={heater.id} onPick={selection.onPick} field="heaterDuty"
              label={`编辑 ${heater.tag} 热负荷，已应用 ${duty} kW`}
              scale={scale} activeUnit={activeUnit} onUnit={onUnit}>
              <UnitSymbol kind="heater" />
              <Caption unit={heater} name="加热器" y={78} />
              <g data-quick="heat" transform="translate(0 124)">
                <rect x={-dutyWidth / 2} y="-15" width={dutyWidth} height="29" rx="8" fill="#fff2e3" stroke="#edc8a1" />
                <text className="pfd-duty" x="-9" y="4.5" fill="#ae5017" textAnchor="middle">{duty} kW</text>
                <path transform={`translate(${dutyWidth / 2 - 46} 0)`} d="M23 5l1-4 8-8 3 3-8 8z M30-5l3 3"
                  stroke="#b45114" strokeWidth="1.5" fill="none" />
              </g>
            </EditableDevice>
            <UnitTarget unit={valve} name="节流阀" scale={scale} active={activeUnit}
              onPick={selection.onPick} onOpen={() => onUnit(valve.id)} />
            <UnitTarget unit={flash} name="闪蒸罐" scale={scale} active={activeUnit}
              onPick={selection.onPick} onOpen={() => onUnit(flash.id)} />
          </g>
        </>
      }}
    </DiagramViewport>
  )
}
