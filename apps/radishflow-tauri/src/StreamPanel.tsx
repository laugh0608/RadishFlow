import type { GraphView, Snapshot, StreamResult, UnitView } from './protocol'
import { reading, type Action, type Device, type Navigation } from './streamNavigation'
import { molarPercent, properties, propertiesLabels, valueText } from './streamValues'

type Props = {
  graph: GraphView
  snapshot: Snapshot
  nav: Navigation
  go: (action: Action) => void
}

function PhaseTable({ graph, stream }: { graph: GraphView, stream: StreamResult }) {
  const phases = ['overall', 'liquid', 'vapor'].map(label => stream.phases.find(p => p.label === label))
  const [overall, ...split] = phases
  const rows = [
    ['相分率', phases.map(p => p?.phaseFraction)],
    ['mol/s', [stream.totalMolarFlowMolS, ...split.map(p => p && stream.totalMolarFlowMolS * p.phaseFraction)]],
    ['焓 J/mol', [overall?.molarEnthalpyJPerMol ?? stream.overallMolarEnthalpyJPerMol,
      ...split.map(p => p?.molarEnthalpyJPerMol)]],
    ...graph.components.map(c => [c.id, [
      molarPercent(stream.overallMoleFractions[c.id]),
      ...split.map(p => molarPercent(p?.moleFractions[c.id])),
    ]] as const),
  ] as const
  return <section className="phase-table">
    <h3>分相与组成 <span>组成 mol%</span></h3>
    <div className="grid-scroll">
      <table aria-label="分相与组成">
        <thead><tr><th>属性</th><th>总体</th><th>液相</th><th>气相</th></tr></thead>
        <tbody>{rows.map(([label, values]) =>
          <tr key={label}><th>{label}</th>
            {values.map((x, i) => <td key={i} title={x?.toString()}>{valueText(x, 4)}</td>)}
          </tr>)}</tbody>
      </table>
    </div>
  </section>
}

const devices: Record<string, Device> = {
  'u-flash': 'u-flash', 'u-valve': 'u-valve', 'u-feed': 'feedTemperature', 'u-heater': 'heaterDuty',
}

function ConnectedUnit({ unit, direction, go }: {
  unit: UnitView, direction: string, go: Props['go']
}) {
  const device = devices[unit.id]
  return <button disabled={!device} onClick={() => go({ type: 'device', device })}>
    {direction}　{unit.tag} · {unit.id}
  </button>
}

export function StreamPanel({ graph, snapshot, nav, go }: Props) {
  const { target, mode } = nav
  if (target?.kind !== 'stream') return null
  const { id, details, origin } = target
  const s = graph.streams.find(s => s.id === id)
  const r = reading(snapshot, id)
  if (!s || !r) return null
  const full = details || mode === 'expanded'
  const numbers = properties(r)
  return <aside className="stream-panel" aria-label="流股信息">
    <h2 id="stream-card" tabIndex={-1}>{s.tag} · {full ? '流股详情' : '流股'}
      <button onClick={() => go({ type: 'device', device: null })}>物性方法</button>
    </h2>
    <section>
      <h3>{s.name} <span>{s.id}</span></h3>
      <dl>{propertiesLabels.map((label, i) =>
        <div key={label}><dt>{label}</dt><dd>{valueText(numbers[i])}</dd></div>)}</dl>
      <div className="row">
        {origin ? <button id="back-to-table" className="primary" onClick={() => go({ type: 'return' })}>
          返回原表</button> : !mode &&
          <button onClick={() => go({ type: 'table', mode: 'bottom' })}>流股表</button>}
        {!full && <button onClick={() => go({ type: 'details', id })}>查看详情</button>}
      </div>
    </section>
    {full && <>
      <PhaseTable graph={graph} stream={r} />
      <section>
        <h3>连接</h3>
        {graph.units.map(unit => {
          const port = unit.ports.find(p => p.kind === 'material' && p.streamId === id)
          return port && <ConnectedUnit key={unit.id} unit={unit} go={go}
            direction={port.direction === 'outlet' ? '上游' : '下游'} />
        })}
      </section>
    </>}
  </aside>
}

export function UnitPanel({ graph, snapshot, unit, go }: Pick<Props, 'graph' | 'snapshot' | 'go'> & { unit: UnitView }) {
  const step = snapshot.result?.readings.steps.find(s => s.unitId === unit.id)
  const b = step?.energyBalance
  return <aside className="stream-panel">
    <h2>{unit.tag} · {unit.id === 'u-flash' ? '闪蒸罐' : '节流阀'}
      <button onClick={() => go({ type: 'device', device: null })}>物性方法</button>
    </h2>
    <section>
      <h3>连接 <span>{unit.id}</span></h3>
      {unit.ports.map(port => {
        const stream = graph.streams.find(s => s.id === port.streamId)
        return stream && <button key={port.name} disabled={!reading(snapshot, stream.id)}
          onClick={() => go({ type: 'details', id: stream.id })}>
          {port.direction === 'outlet' ? '出口' : '入口'}　{stream.tag} · {stream.name}
        </button>
      })}
    </section>
    <section>
      <h3>单元能量收支 <span>W</span></h3>
      <dl>
        <dt>入口焓流</dt><dd>{valueText(b?.inletEnthalpyFlowW)}</dd>
        <dt>出口焓流</dt><dd>{valueText(b?.outletEnthalpyFlowW)}</dd>
        <dt>热负荷</dt><dd>{valueText(b?.heatDutyW)}</dd>
        <dt>残差</dt><dd>{valueText(b?.residualW)}</dd>
        <dt>归一化残差 (1)</dt><dd>{valueText(b?.scaledResidual)}</dd>
      </dl>
    </section>
  </aside>
}
