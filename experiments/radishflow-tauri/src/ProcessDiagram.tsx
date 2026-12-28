import { useState, type KeyboardEvent, type ReactNode } from 'react'
import type { ReadOnlyUnit } from './streamNavigation'
import type { FieldKey, Snapshot, StreamResult, UnitView } from './protocol'
import { DiagramViewport } from './DiagramViewport'
import './diagram.css'

const ink = '#17333f'
const pipe = '#456777'
const gas = '#137bc5'
const liquid = '#008773'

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
        <feDropShadow dx="0" dy="3" stdDeviation="3" floodColor="#264752" floodOpacity=".13" />
      </filter>
    </defs>
  )
}

type Selection = {
  selected: FieldKey | null
  onSelect: (field: FieldKey) => void
}

type DeviceProps = Selection & {
  field: FieldKey
  label: string
  children: ReactNode
}

// Defer Space until release so holding it can pan from a focused object.
function activation(enter: () => void, space = enter) {
  const eligible = (e: KeyboardEvent) => !e.repeat && !e.nativeEvent.isComposing &&
    e.keyCode !== 229 && !e.metaKey && !e.ctrlKey && !e.altKey && !e.shiftKey
  return {
    onKeyDown(e: KeyboardEvent) {
      if (e.key === 'Enter' && eligible(e)) {
        e.preventDefault()
        enter()
      }
    },
    onKeyUp(e: KeyboardEvent) {
      if (e.key === ' ' && !e.defaultPrevented && eligible(e)) space()
    },
  }
}

function EditableDevice({ field, label, selected, onSelect, children }: DeviceProps) {
  const [focused, setFocused] = useState(false)
  const active = selected === field
  const feed = field === 'feedTemperature'
  return (
    <g role="button" tabIndex={0} aria-label={label} aria-pressed={active} data-field={field}
      transform={feed ? 'translate(58 0)' : 'translate(248 0)'} cursor="pointer"
      onFocus={() => setFocused(true)} onBlur={() => setFocused(false)}
      onClick={() => onSelect(field)}
      {...activation(() => onSelect(field))}>
      <title>{label}</title>
      <rect x={feed ? -49 : -60} y={feed ? -36 : -56} width={feed ? 98 : 120} height={feed ? 136 : 202}
        rx="12" fill="transparent" stroke={active ? liquid : focused ? gas : 'none'}
        strokeDasharray={focused ? '5 3' : undefined} strokeWidth="1.8" vectorEffect="non-scaling-stroke" />
      {children}
    </g>
  )
}

function Equipment() {
  return (
    <g stroke={pipe} strokeWidth="2.2" fill="url(#pfd-metal)" filter="url(#pfd-depth)">
      <g transform="translate(450 0)">
        <path d="M-3 -14v-29h6v29" />
        <rect x="-22" y="-48" width="44" height="9" rx="2" fill="#71909d" />
        <path d="M-43 -24L42 24V-24L-43 24Z" fill="url(#pfd-valve)" />
        <path d="M-47 -25h6v50h-6zM41 -25h6v50h-6z" />
        <circle r="10" fill="#f7fbfc" />
        <path d="M-4 -3h8" stroke="#adc3cc" />
      </g>
      <g transform="translate(645 0)">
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
      </g>
    </g>
  )
}

type Stream = { id: string; tag: string; reading: StreamResult | undefined }

type StreamSelection = {
  activeStream: string | null
  onStream: (id: string) => void
  onStreamDetails: (id: string) => void
}

type DiagramProps = Selection & StreamSelection & {
  snapshot: Snapshot
  expanded: boolean
  onUnit: (id: ReadOnlyUnit) => void
  activeUnit?: string
}

function temperature(s: Stream) {
  return `${s.reading?.temperatureK.toFixed(2) ?? '—'} K`
}

function pressure(s: Stream) {
  return `${s.reading ? (s.reading.pressurePa / 1000).toFixed(0) : '—'} kPa`
}

function describe(s: Stream) {
  const values = s.reading
    ? `${temperature(s)}，${pressure(s)}，${s.reading.totalMolarFlowMolS.toFixed(4)} mol/s`
    : '暂无结果'
  return `${s.tag} ${values}`
}

function StreamTarget({ stream, selection, children }: {
  stream: Stream; selection: StreamSelection; children: ReactNode
}) {
  const { id, reading } = stream
  const { activeStream, onStream, onStreamDetails } = selection
  const product = (target: EventTarget) => target instanceof Element && target.closest('[data-pfd-product]')
  // A connector and its product symbol share a single keyboard stop.
  return (
    <g className="pfd-target" role="button" data-pfd-stream={id}
      aria-label={describe(stream)} aria-pressed={!!reading && activeStream === id}
      aria-disabled={!reading} tabIndex={reading ? 0 : undefined}
      onClick={reading ? event => {
        if (event.detail > 1) return
        if (product(event.target)) onStreamDetails(id)
        else onStream(id)
      } : undefined}
      onDoubleClick={reading ? event => {
        if (!product(event.target)) onStreamDetails(id)
      } : undefined}
      {...reading && activation(() => onStreamDetails(id), () => onStream(id))}>
      <title>{stream.tag} · {reading ? '单击选择，双击或按回车查看详情' : '暂无当前结果'}</title>
      {children}
    </g>
  )
}

function Pipe({ stream, from, to }: { stream: Stream; from: number; to: number }) {
  return (
    <g fill={pipe} textAnchor="middle">
      <path d={`M${from} 0H${to}`} stroke="transparent" strokeWidth="22" />
      <path className="pfd-line" d={`M${from} 0H${to - 5}`} stroke={pipe} strokeWidth="2.5" />
      <path d={`M${to} 0l-10 -5v10Z`} />
      <g transform={`translate(${(from + to) / 2} -56)`}>
        <rect className="pfd-mark" x="-40" y="-21" rx="8" width="80" height="70" fill="transparent" />
        <text fontWeight="650" fontSize="18">{stream.tag}</text>
        <text y="21">{temperature(stream)}</text>
        <text y="41">{pressure(stream)}</text>
      </g>
    </g>
  )
}

function Product({ stream, vapor }: { stream: Stream; vapor: boolean }) {
  const color = vapor ? gas : liquid
  const label = vapor ? '气相' : '液相'
  const y = vapor ? -160 : 160
  const route = `M645 ${vapor ? -107 : 109}V${y * 0.925}Q645 ${y} 657 ${y}H900`
  return (
    <g>
      <path d={route} fill="none" stroke="transparent" strokeWidth="22" />
      <path className="pfd-line" d={route} fill="none" stroke={color} strokeWidth="2.5" />
      <g transform={`translate(941 ${y})`} data-pfd-product={stream.id}>
        {stream.reading && <title>查看 {stream.tag} {label}产品详情</title>}
        <rect x="-43" y="-30" width="86" height="91" fill="transparent" />
        <path d="M-40 0l-11 -5.5v11Z" fill={color} />
        <g stroke={color} filter="url(#pfd-depth)">
          <path d="M-40 -26H9L40 0 9 26H-40Z" fill={vapor ? '#e1f2ff' : '#dcf5ef'} strokeWidth="2.4" />
          <path d="M-38 -24H8L36 0" fill="none" stroke="white" strokeWidth="2" />
          <path d="M-21 0H3M-6 -9L3 0 -6 9M12 -11V11" fill="none" strokeWidth="3.3" />
        </g>
        <text y="53" fill={color} textAnchor="middle" fontWeight="600">产品</text>
      </g>
      <g transform={`translate(700 ${y - 108})`}>
        <rect className="pfd-mark" width="184" height="97" rx="12" fill="white" stroke="#cddfe2" />
        <circle cx="18" cy="22" r="4.5" fill={color} />
        <text x="30" y="28" fill={color} fontWeight="650">{stream.tag} · {label}</text>
        <text data-pfd-flow={stream.id} x="14" y="58" fill={ink} fontSize="23" fontWeight="650">
          {stream.reading?.totalMolarFlowMolS.toFixed(4) ?? '—'}
          <tspan fontSize="15" fontWeight="450" fill={pipe}> mol/s</tspan>
        </text>
        <text x="14" y="82" fill={pipe} fontSize="14.5">{temperature(stream)} · {pressure(stream)}</text>
      </g>
    </g>
  )
}

function UnitTarget({ unit, name, active, onClick, children }: {
  unit: UnitView, name: string, active?: string, onClick: () => void, children: ReactNode
}) {
  return <g className="pfd-target" role="button" tabIndex={0} data-pfd-unit={unit.id}
    aria-label={`选择 ${unit.tag} ${name}`} aria-pressed={active === unit.id} onClick={onClick}
    {...activation(onClick)}>
    <title>选择 {unit.tag} {name}</title>
    {children}
  </g>
}

function Caption({ unit, name, x, y }: { unit: UnitView; name: string; x: number; y: number }) {
  return (
    <g transform={`translate(${x} ${y})`} textAnchor="middle">
      <text fill={ink} fontSize="20" fontWeight="700" letterSpacing=".4">{unit.tag}</text>
      <text fill={pipe} y="24">{name}</text>
    </g>
  )
}

/** Fixed sample layout. Resolve ports and readings by ID, never by row position. */
export function ProcessDiagram({ snapshot, expanded, selected, onSelect, onUnit, activeUnit, ...selection }: DiagramProps) {
  const { graph, result } = snapshot
  if (!graph) return null
  const unit = (id: string) => graph.units.find(u => u.id === id)
  const feed = unit('u-feed')
  const heater = unit('u-heater')
  const valve = unit('u-valve')
  const flash = unit('u-flash')
  if (!feed || !heater || !valve || !flash) return null

  const outlet = (source: UnitView, name: string, sink?: UnitView): Stream | undefined => {
    const id = source.ports.find(p => p.name === name)?.streamId
    if (!id || (sink && !sink.ports.some(p => p.name === 'inlet' && p.streamId === id))) return
    const stream = graph.streams.find(s => s.id === id)
    if (!stream) return
    return { id, tag: stream.tag, reading: result?.readings.streams.find(s => s.id === id) }
  }
  const inlet = outlet(feed, 'outlet', heater)
  const heated = outlet(heater, 'outlet', valve)
  const throttled = outlet(valve, 'outlet', flash)
  const vapor = outlet(flash, 'vapor')
  const liquidOut = outlet(flash, 'liquid')
  const duty = heater.heatDutyW == null ? '—' : heater.heatDutyW / 1000
  const title = `${feed.tag} 进料、${heater.tag} 加热、${valve.tag} 节流与 ${flash.tag} 闪蒸流程`

  return (
    <DiagramViewport expanded={expanded} active={selected ?? activeUnit ?? selection.activeStream}
      feed={graph.streams.find(s => s.feed)?.feed}>
      <title id="pfd-title">{title}</title>
      <desc id="pfd-description">
        拖动空白处平移，按住空格可从图元拖动。滚轮缩放，按 0 适配全图。
        {heater.tag} 已应用热负荷 {duty} kW。
        {[inlet, heated, throttled, vapor, liquidOut].map(s => s && describe(s) + '。')}
      </desc>
      <Materials />
      <g transform="translate(0 310)">
        <g key={result?.resultId}>
          {inlet && <StreamTarget stream={inlet} selection={selection}>
            <Pipe stream={inlet} from={98} to={195} />
          </StreamTarget>}
          {heated && <StreamTarget stream={heated} selection={selection}>
            <Pipe stream={heated} from={301} to={403} />
          </StreamTarget>}
          {throttled && <StreamTarget stream={throttled} selection={selection}>
            <Pipe stream={throttled} from={497} to={586} />
          </StreamTarget>}
          {vapor && <StreamTarget stream={vapor} selection={selection}>
            <Product stream={vapor} vapor />
          </StreamTarget>}
          {liquidOut && <StreamTarget stream={liquidOut} selection={selection}>
            <Product stream={liquidOut} vapor={false} />
          </StreamTarget>}
        </g>
        <Equipment />
        <EditableDevice field="feedTemperature" label={`编辑 ${feed.tag} 进料温度`}
          selected={selected} onSelect={onSelect}>
          <g stroke="#10796c" filter="url(#pfd-depth)">
            <path d="M-36 -26H6L40 0 6 26H-36L-20 0Z" fill="url(#pfd-feed)" strokeWidth="2.4" />
            <path d="M-8 0H16M7 -9l9 9-9 9" fill="none" strokeWidth="3.4" />
          </g>
          <Caption unit={feed} name="原料进料" x={0} y={62} />
        </EditableDevice>
        <EditableDevice field="heaterDuty" label={`编辑 ${heater.tag} 热负荷，已应用 ${duty} kW`}
          selected={selected} onSelect={onSelect}>
          <g stroke={pipe} strokeWidth="2.2" fill="url(#pfd-metal)" filter="url(#pfd-depth)">
            <path d="M-53 -7H53V7H-53Z" />
            <circle r="46" fill="url(#pfd-heat)" stroke="#bd581d" strokeWidth="2.4" />
            <circle r="39" fill="#fffdf7" stroke="#f0b577" strokeWidth="1.5" />
            <path d="M-39 0H-27L-17 -18 -5 18 8 -18 21 14 27 0H39"
              fill="none" stroke="#de6925" strokeWidth="4" />
          </g>
          <Caption unit={heater} name="加热器" x={0} y={78} />
          <text y="132" textAnchor="middle" fontSize="18" fontWeight="650" fill="#b95416">{duty} kW</text>
        </EditableDevice>
        <UnitTarget unit={valve} name="节流阀" active={activeUnit} onClick={() => onUnit('u-valve')}>
          <rect className="pfd-mark" x="400" y="-54" width="100" height="154" rx="12" fill="transparent" />
          <Caption unit={valve} name="节流阀" x={450} y={62} />
        </UnitTarget>
        <UnitTarget unit={flash} name="闪蒸罐" active={activeUnit} onClick={() => onUnit('u-flash')}>
          <rect className="pfd-mark" x="593" y="-104" width="104" height="221" rx="14" fill="transparent" />
          <rect x="699" y="-32" width="100" height="72" fill="transparent" />
          <Caption unit={flash} name="闪蒸罐" x={750} y={-5} />
        </UnitTarget>
      </g>
    </DiagramViewport>
  )
}
