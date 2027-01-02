import { type current, reviewedOutlet, send } from './connection'
import type { GraphView, Snapshot, StreamView, UnitView } from './protocol'
import { Icon } from './Icon'
import { sampleConnections, type ObjectRef } from './diagramObjects'
import { connections, watchedProducts } from './cardModel'
import { feedSource } from './materialPorts'
import { reading, type Action } from './streamNavigation'
import { valueText } from './streamValues'
import { Specification } from './Specification'
import type { Wiring } from './ModelTopology'
import { FeedSpecification } from './FeedSpecification'
import { EquipmentSpecification } from './EquipmentSpecification'
import { HeaterEntry } from './HeaterTask'
import { workbenchStatus } from './workbenchStatus'

type Props = {
  graph: GraphView
  snapshot: Snapshot
  status: ReturnType<typeof current>
  unit: UnitView
  tab: number
  wire?: Wiring
  showPackage: () => void
  activate: (index: number) => void
  go: (action: Action) => void
  locate: (object: ObjectRef) => void
}

type Readings = Pick<Props, 'unit' | 'graph' | 'snapshot' | 'go' | 'locate'>

function Products({ unit, graph, snapshot, go, locate }: Readings) {
  const watch = watchedProducts(graph, unit)
  if (!watch) return null
  const flow = (s?: StreamView) => s && reading(snapshot, s.id)?.totalMolarFlowMolS
  const gas = flow(watch.vapor)
  const liquid = flow(watch.liquid)
  const share = gas != null && liquid != null && gas + liquid > 0 ? gas / (gas + liquid) * 100 : undefined
  return <div className="split">
    <h3>气液分配 <small>/ mol/s</small><span className="grow" />
      <button className="link show-flows" onClick={() => go({ type: 'table', mode: 'bottom' })}>
        <Icon name="table" />流股表</button>
    </h3>
    {share != null && <div className="split-bar" aria-hidden="true"><i style={{ width: share + '%' }} /></div>}
    {[watch.vapor, watch.liquid].map((s, index) => <button key={index} data-stream={s?.id}
      className={'outflow ' + (index ? 'liquid' : 'vapor')} disabled={flow(s) == null}
      onClick={() => s && locate({ kind: 'stream', id: s.id })}>
      <i />{s?.tag} <small>{index ? '液相' : '气相'}</small><span className="grow" />
      <b>{!s ? '连接已变' : valueText(flow(s), 4)}</b><Icon name="flow" />
    </button>)}
    <small>关注结果 · {sampleConnections(graph)?.flash.tag}
      {share != null ? '　气相占比 ' + valueText(share, 2) + '%' :
        gas === 0 && liquid === 0 ? '　总流量为零，暂无占比' : '　暂无完整出口读数'}</small>
  </div>
}

function Summary(props: Readings) {
  const { snapshot, unit, graph, locate } = props
  const links = connections(graph, unit)
  const heater = unit.kind === 'heater'
  const feed = unit.kind === 'feed' && links.find(c => c.port.direction === 'outlet')?.stream.feed
  if (!snapshot.result) return <div className="no-readings">
    <b>暂无当前结果</b>
    <small>{snapshot.library?.active?.authoring ? workbenchStatus(snapshot).status :
      snapshot.controls.mode === 'paused' ? '自动计算已暂停。' :
      snapshot.package.bound ? '等本次计算通过复核后显示读数。' : '确认物性包并完成计算后显示读数。'}</small>
  </div>
  return <div className="readings">
    {heater && <>
      <h3>进出口温度<span className="ready">已应用 {unit.heatDutyW == null ? '—' : unit.heatDutyW / 1000 + ' kW'}</span></h3>
      <div className="end-temps">
        {(['inlet', 'outlet'] as const).map(direction => {
          const stream = links.find(c => c.port.direction === direction)?.stream
          const r = stream && reading(snapshot, stream.id)
          return <div key={direction} data-stream={stream?.id}>
            <button className="link" disabled={!r} onClick={() => stream && locate({ kind: 'stream', id: stream.id })}>
              <Icon name="fit" />{stream?.tag ?? '未连接'}
            </button>
            <b>{valueText(r?.temperatureK, 2)} <small>K</small></b>
          </div>
        })}
        <Icon name="flow" />
      </div>
      <Products {...props} />
    </>}
    {!heater && feed && <>
      <h3>已应用进料</h3>
      <dl><dt>压力 (Pa)</dt><dd>{valueText(feed.pressurePa, 0)}</dd>
        <dt>流量 (mol/s)</dt><dd>{valueText(feed.totalMolarFlowMolS, 4)}</dd></dl>
    </>}
    {!!snapshot.controls.pendingDrafts && <small>保存仅写入已应用的规格。</small>}
  </div>
}

function Results(props: Readings) {
  const { graph, snapshot, unit, locate } = props
  const b = snapshot.result?.readings.steps.find(s => s.unitId === unit.id)?.energyBalance
  if (!snapshot.result) return <Summary {...props} />
  return <div className="readings">
    <h3>设备自身结果 <span>已应用规格</span></h3>
    {unit.kind === 'heater' && <HeaterEntry snapshot={snapshot} unitId={unit.id} fromResult />}
    {!!snapshot.controls.pendingDrafts && <small>读数不含未应用草稿。</small>}
    {connections(graph, unit).map(({ port, stream }) => {
      const r = reading(snapshot, stream.id)
      return <div className="port-reading" key={port.name}>
        <button className="link" disabled={!r} onClick={() => locate({ kind: 'stream', id: stream.id })}>
          <Icon name="fit" />{stream.tag}</button>
        <small>{port.direction === 'inlet' ? '入口' : '出口'} · {port.name}</small>
        <div>{r ? [valueText(r.temperatureK, 2) + ' K', valueText(r.pressurePa, 0) + ' Pa',
          valueText(r.totalMolarFlowMolS, 4) + ' mol/s'].join('　') : '暂无当前读数'}</div>
      </div>
    })}
    <h3>单元能量收支 <span>W</span></h3>
    {b ? <dl>
      <dt>入口焓流</dt><dd>{valueText(b.inletEnthalpyFlowW)}</dd>
      <dt>出口焓流</dt><dd>{valueText(b.outletEnthalpyFlowW)}</dd>
      <dt>实际热负荷</dt><dd>{valueText(b.heatDutyW)}</dd>
      <dt>残差</dt><dd>{valueText(b.residualW)}</dd>
      <dt>归一化残差 (1)</dt><dd>{valueText(b.scaledResidual)}</dd>
    </dl> : <small>该步骤未提供能量收支。</small>}
    <Products {...props} />
  </div>
}

export function UnitPanel(props: Props) {
  const { graph, snapshot, status, unit, tab, go, locate, wire } = props
  const draft = snapshot.drafts.find(d => d.unitId === unit.id)
  if (tab === 0 && draft?.feed && feedSource(snapshot, draft.feed.streamId)?.id === unit.id) {
    const feed = draft.feed
    const stream = graph.streams.find(s => s.id === feed.streamId)
    if (stream) return <FeedSpecification key={JSON.stringify([unit.id, feed.streamId])} feed={feed} stream={stream}
      draft={draft} snapshot={snapshot} status={status} activate={props.activate} />
  }
  if (tab === 0 && draft?.equipment) return <EquipmentSpecification key={unit.id}
    draft={draft} equipment={draft.equipment} snapshot={snapshot} status={status} activate={props.activate} wire={wire} />
  if (tab === 0 && draft?.canEdit && !draft.feed && draft.field !== 'equipment') return <Specification
    key={JSON.stringify([unit.id, reviewedOutlet(graph, unit.id)])} snapshot={snapshot} status={status}
    draft={draft} activate={props.activate}>
    <Summary {...props} />
  </Specification>
  const outlet = reviewedOutlet(graph, unit.id)
  const applied = unit.kind === 'feed' && graph.streams.find(s => s.id === outlet)?.feed
  const review = snapshot.controls.basis?.reviews.find(row => row.unitId === unit.id)
  const incomplete = applied && graph.components.some(c => !Object.hasOwn(applied.overallMoleFractions, c.id))
  const label = review ? '进料待复核' : incomplete ? '进料待补全' :
    wire && unit.kind === 'feed' && !applied ? '进料待配置' : '已应用规格'
  return <>
    <div className="card-scroll" tabIndex={0}>
      {tab === 0 ? <>
        <h3>{label} <span>只读</span></h3>
        {draft?.diagnostic && <p role="status">{draft.diagnostic.message} · {draft.diagnostic.code}</p>}
        {snapshot.controls.basis && unit.kind === 'feed' && outlet && <>
          {applied && <dl>
            <dt>有效温度</dt><dd>{applied.temperatureK} K</dd>
            <dt>有效绝压</dt><dd>{applied.pressurePa} Pa</dd>
            <dt>总摩尔流量</dt><dd>{applied.totalMolarFlowMolS} mol/s</dd>
            {graph.components.map(c => <div key={c.id}>
              <dt>{c.name}</dt><dd>{valueText(applied.overallMoleFractions[c.id], 6)} mol/mol</dd>
            </div>)}
          </dl>}
          <button onClick={props.showPackage}><Icon name="lab" />核对物性与组分</button>
        </>}
        {draft?.dirty && draft.draftId && <button id="discard-draft"
          disabled={!!status.pending || !snapshot.controls.canEdit || !!snapshot.close || !!snapshot.library?.delivery}
          onClick={() => send({ command: 'discard_draft', payload: { draftId: draft.draftId } })}>放弃草稿</button>}
        <dl><dt>设备名称</dt><dd>{unit.name}</dd>
          {unit.outletPressurePa != null && <><dt>出口压力 (Pa)</dt><dd>{valueText(unit.outletPressurePa, 0)}</dd></>}
          {unit.outletTemperatureK != null && <><dt>出口温度 (K)</dt><dd>{valueText(unit.outletTemperatureK, 2)}</dd></>}
          <dt>物性方法</dt><dd>{snapshot.package.bound ? 'PR76 · 已绑定' :
            graph.propertyPackageId ? '物性包待确认' : 'PR76 · 未绑定物性包'}</dd></dl>
      </> : tab === 1 ? <Results {...props} /> : <div className="connections">
        <h3>物料端口 <span>{unit.tag}</span></h3>
        {unit.ports.filter(p => p.kind === 'material').map(port => {
          const stream = graph.streams.find(s => s.id === port.streamId)
          if (wire) return <button key={port.name} disabled={!wire.enabled}
            onClick={() => wire.pick({ unitId: unit.id, port: port.name }, port.streamId)}>
            {port.direction === 'outlet' ? '出口' : '入口'} <small>{port.name}</small>
            <span className="grow" />{stream?.tag ?? '连接'}<Icon name="link" />
          </button>
          return <button key={port.name} disabled={!stream} onClick={() => stream && (reading(snapshot, stream.id)
            ? go({ type: 'details', id: stream.id }) : locate({ kind: 'stream', id: stream.id }))}>
            {port.direction === 'outlet' ? '出口' : '入口'} <small>{port.name}</small>
            <span className="grow" />{stream?.tag ?? '未连接'}<Icon name="flow" />
          </button>
        })}
      </div>}
    </div>
    <footer className="card-actions">
      {wire ? <button className="wire-danger" disabled={!wire.enabled || wire.busy}
        onClick={() => wire.remove('unit', unit.id)}>删除设备…</button>
        : <button onClick={() => go({ type: 'table', mode: 'bottom' })}><Icon name="table" />流股表</button>}
      <button className="primary" onClick={() => locate({ kind: 'unit', id: unit.id })}><Icon name="fit" />定位</button>
    </footer>
  </>
}
