import type { GraphView, Snapshot, StreamResult } from './protocol'
import { reading, type Action, type Navigation } from './streamNavigation'
import { Icon } from './Icon'
import { feedSource, materialPorts } from './materialPorts'
import { emptyComposition, emptyOutlet, molarPercent, properties, propertiesLabels, valueText } from './streamValues'

type Props = {
  graph: GraphView
  snapshot: Snapshot
  nav: Navigation
  tab: number
  go: (action: Action) => void
}

function PhaseTable({ graph, stream }: { graph: GraphView, stream: StreamResult }) {
  const empty = emptyOutlet(stream)
  const phases = ['overall', 'liquid', 'vapor'].map(label => stream.phases.find(p => p.label === label))
  const [overall, ...split] = phases
  const rows = [
    ['相分率', phases.map(p => p?.phaseFraction)],
    ['mol/s', [stream.totalMolarFlowMolS, ...split.map(p => p && stream.totalMolarFlowMolS * p.phaseFraction)]],
    ['焓 J/mol', [overall?.molarEnthalpyJPerMol ?? stream.overallMolarEnthalpyJPerMol,
      ...split.map(p => p?.molarEnthalpyJPerMol)]],
    ...graph.components.map(c => [c.id, [
      empty ? undefined : molarPercent(stream.overallMoleFractions[c.id]),
      ...split.map(p => molarPercent(p?.moleFractions[c.id])),
    ]] as const),
  ] as const
  return <section className="phase-table">
    <h3>分相与组成 <span>组成 mol%</span></h3>
    {empty && <small>{emptyComposition}</small>}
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

export function StreamPanel({ graph, snapshot, nav, go, tab }: Props) {
  const { target } = nav
  if (target?.kind !== 'stream' || !target.details) return null
  const { id, origin } = target
  const s = graph.streams.find(s => s.id === id)
  const r = reading(snapshot, id)
  if (!s || !r) return null
  const numbers = properties(r)
  const ports = materialPorts(graph, id)
  const source = feedSource(snapshot, id)
  return <>
    <div className="card-scroll" tabIndex={0}>
      {!!snapshot.controls.pendingDrafts && <small>读数仅含已应用规格，草稿未参与计算。</small>}
      {tab === 0 ? <>
        <h3>{s.name} <span>{s.id}</span></h3>
        <dl>{propertiesLabels.map((label, i) =>
          <div key={label}><dt>{label}</dt><dd>{valueText(numbers[i])}</dd></div>)}</dl>
        <h3>相分率 <span>mol/mol</span></h3>
        <dl>{(['liquid', 'vapor'] as const).map(phase =>
          <div key={phase}><dt>{phase === 'liquid' ? '液相' : '气相'}</dt>
            <dd>{valueText(r.phases.find(p => p.label === phase)?.phaseFraction)}</dd></div>)}</dl>
      </> : tab === 1 ? <PhaseTable graph={graph} stream={r} /> : <div className="connections">
        <h3>物料连接 <span>{s.tag}</span></h3>
        {ports.map(({ unit, port }) => {
          return <button key={JSON.stringify([unit.id, port.name])}
            onClick={() => go({ type: 'device', device: unit.id })}>
            {port.direction === 'outlet' ? '上游' : '下游'} <small>{port.name}</small>
            <span className="grow" />{unit.tag} · {unit.id}<Icon name="flow" />
          </button>
        })}
        {!ports.some(c => c.port.direction === 'inlet') && <p>去向　流程外</p>}
      </div>}
    </div>
    <footer className="card-actions">
      {source && <button id="edit-feed-source"
        onClick={() => go({ type: 'device', device: source.id })}>
        <Icon name="edit" />编辑进料规格</button>}
      {origin ? <button id="back-to-table" className="primary" onClick={() => go({ type: 'return' })}>
        <Icon name="table" />返回原表</button> :
        <button className="primary" onClick={() => go({ type: 'table', mode: 'bottom' })}>
          <Icon name="table" />流股表</button>}
    </footer>
  </>
}
