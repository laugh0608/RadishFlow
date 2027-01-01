import { useLayoutEffect, useRef, type KeyboardEvent, type MouseEvent, type ReactNode } from 'react'
import type { Navigation } from './streamNavigation'
import type { FieldKey, GraphView, Snapshot, StreamResult, StreamView, UnitView } from './protocol'
import { DiagramViewport, useDrawingArea } from './DiagramViewport'
import { sampleDrawing, type ObjectRef } from './diagramObjects'
import { overviewRows } from './diagramOverview'
import { Icon } from './Icon'
import { plainActivation } from './workbenchKeys'
import './diagram.css'

const ink = '#172f38'
const pipe = '#476673'
const gas = '#1978bf'
const liquid = '#008a78'

function Materials() {
  return (
    <defs>
      <linearGradient id="pfd-metal">
        <stop stopColor="#bcd0d7" />
        <stop offset=".18" stopColor="#e8f0f2" />
        <stop offset=".35" stopColor="#fafcfc" />
        <stop offset=".7" stopColor="#e1ecef" />
        <stop offset="1" stopColor="#b4cbd3" />
      </linearGradient>
      <linearGradient id="pfd-valve" x2="0" y2="1">
        <stop stopColor="#fff" />
        <stop offset="1" stopColor="#ccdce1" />
      </linearGradient>
      <linearGradient id="pfd-liquid">
        <stop stopColor="#55b8ad" />
        <stop offset=".3" stopColor="#a6e4d8" />
        <stop offset=".7" stopColor="#70cfbe" />
        <stop offset="1" stopColor="#37a999" />
      </linearGradient>
      <linearGradient id="pfd-heat" x2=".3" y2="1">
        <stop stopColor="#fff7e6" />
        <stop offset="1" stopColor="#ffdaaf" />
      </linearGradient>
      <linearGradient id="pfd-feed" x2=".15" y2="1">
        <stop stopColor="#f0fffa" />
        <stop offset="1" stopColor="#b9e6da" />
      </linearGradient>
      <filter id="pfd-depth" x="-20%" y="-20%" width="140%" height="155%">
        <feDropShadow dx="0" dy="3" stdDeviation="3" floodColor="#264752" floodOpacity=".12" />
      </filter>
    </defs>
  )
}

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

function gestures(pick: () => void, open: () => void) {
  const direct = (e: MouseEvent) => (e.target as Element).closest('[data-quick], [data-pfd-product]')
  return {
    onClick(e: MouseEvent) {
      if (e.detail > 1) return
      if (direct(e)) open()
      else pick()
    },
    onDoubleClick(e: MouseEvent) {
      // Don't open a different object if the pointer crossed a boundary.
      if (!direct(e) && e.currentTarget.getAttribute('aria-pressed') === 'true') open()
    },
    onKeyDown(e: KeyboardEvent) {
      if (e.key === 'Enter') {
        e.preventDefault()
        if (plainActivation(e.nativeEvent)) open()
      }
    },
    onKeyUp(e: KeyboardEvent) {
      // Space can pan from an SVG object. Native buttons already synthesize a click.
      if (e.key === ' ' && e.currentTarget instanceof SVGElement &&
        !e.defaultPrevented && plainActivation(e.nativeEvent)) pick()
    },
  }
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

function Equipment({ flash }: { flash: boolean }) {
  return (
    <g stroke="#436171" strokeWidth="2.2" fill="url(#pfd-metal)" filter="url(#pfd-depth)">
      {!flash ? <>
        <path d="M-3 -14v-29h6v29" />
        <rect x="-22" y="-48" width="44" height="9" rx="2" fill="#71909d" />
        <path d="M-43 -24L42 24V-24L-43 24Z" fill="url(#pfd-valve)" />
        <path d="M-47 -25h6v50h-6zM41 -25h6v50h-6z" />
        <circle r="10" fill="#f7fbfc" />
        <path d="M-4 -3h8" stroke="#adc3cc" />
      </> : <>
        <path d="M-31 67h9v43h-9zM22 67h9v43h-9zM-38 110h23m30 0h23" />
        <path d="M-7 -93v-14H7v14M-7 95v14H7V95" />
        <rect x="-45" y="-96" width="90" height="193" rx="38" />
        <path d="M-44 -62H44M-44 62H44" stroke="#829ca7" strokeWidth="1.5" />
        <path d="M-44 -45H44M-44 -40H44" strokeDasharray="3 3" strokeWidth="1.7" stroke="#748f99" />
        <path d="M-44 22Q-25 27 -4 22T44 22V59Q43 95 6 96H-6Q-43 95-44 59Z"
          stroke="none" fill="url(#pfd-liquid)" />
        <path d="M-44 22Q-25 27 -4 22T44 22" fill="none" stroke="#158f82" strokeWidth="2" />
        <path d="M-59 -6H-44V6H-59Z" fill="url(#pfd-valve)" />
        <path d="M-44 0h27v8" strokeWidth="3.5" fill="none" />
        <path d="M-31 -54v108" stroke="white" opacity=".55" strokeWidth="5" />
        <g stroke="#258e86" strokeWidth="1.1" fill="#d7fff6">
          <circle cx="-10" cy="42" r="2.8" />
          <circle cx="13" cy="33" r="2.3" />
          <circle cx="5" cy="57" r="3.5" />
          <circle cx="21" cy="49" r="2" />
        </g>
        <path d="M-42 66h84" stroke="#287d7b" opacity=".5" strokeWidth="1.2" />
      </>}
    </g>
  )
}

type Stream = { id: string; tag: string; reading: StreamResult | undefined }

type StreamSelection = {
  activeStream: string | null
  onPick: PickObject
  onStreamDetails: (id: string) => void
}

type DiagramProps = UnitSelection & StreamSelection & {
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
    ? `${temperature(s)}，${pressure(s)}，${s.reading.totalMolarFlowMolS.toFixed(4)} mol/s`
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
          {stream.reading?.totalMolarFlowMolS.toFixed(4) ?? '—'}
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
    <Equipment flash={flash} />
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

// Arbitrary graphs have no reviewed coordinates yet. Keep the object list
// reachable alongside the same panels used on the sample drawing.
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
        </div> : snapshot.library?.active?.authoring ? <div className="overview-empty">
          <h2><Icon name="flow" />空白流程 <small>待补全</small></h2>
          <p>当前没有设备或流股，后续可添加设备、连接物流。</p>
          <p>通过工程菜单关闭案例，随时从本机案例库重新打开。</p>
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
              <g stroke="#10796c" filter="url(#pfd-depth)">
                <path d="M-36 -26H6L40 0 6 26H-36L-20 0Z" fill="url(#pfd-feed)" strokeWidth="2.4" />
                <path d="M-8 0H16M7 -9l9 9-9 9" fill="none" strokeWidth="3.4" />
              </g>
              <Caption unit={feed} name="原料进料" y={63} />
            </EditableDevice>
            <EditableDevice id={heater.id} onPick={selection.onPick} field="heaterDuty"
              label={`编辑 ${heater.tag} 热负荷，已应用 ${duty} kW`}
              scale={scale} activeUnit={activeUnit} onUnit={onUnit}>
              <g stroke={pipe} strokeWidth="2.2" fill="url(#pfd-metal)" filter="url(#pfd-depth)">
                <path d="M-53 -7H53V7H-53Z" />
                <circle r="46" fill="url(#pfd-heat)" stroke="#bd581d" strokeWidth="2.4" />
                <circle r="39" fill="#fffdf7" stroke="#f0b577" strokeWidth="1.5" />
                <path d="M-39 0H-27L-17 -18 -5 18 8 -18 21 14 27 0H39"
                  fill="none" stroke="#de6925" strokeWidth="4" />
              </g>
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
