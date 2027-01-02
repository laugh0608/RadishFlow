import { Modal } from './Modal'
import { send } from './connection'
import type { ObjectRef } from './diagramObjects'
import type { BasisView } from './basisProtocol'
import type { GraphView } from './protocol'
import { modelFeeds, reviewBasis, type Selection } from './componentSelection'
import { Icon } from './Icon'

export function CaseUpgrade({ upgradeId, pending, closing }: {
  upgradeId: string, pending: boolean, closing: boolean
}) {
  const choose = (confirm: boolean) => !pending && send({ command: 'resolve_upgrade', payload: { upgradeId, confirm } })
  return <Modal titleId="upgrade-title" cancel={() => choose(false)}>
    <h2 id="upgrade-title">升级本机案例清单并保存？</h2>
    <p>保存物性包和组分需要把清单从 v5 升级到 v6。旧版工作台可能无法打开该案例，升级后不会自动降级。</p>
    <p>保留初始版本 V0，工程 v4 与布局 v1 格式不变。取消会返回编辑，不写入本次修改。</p>
    <div className="row">
      <button id="cancel-upgrade" disabled={pending} onClick={() => choose(false)}>取消</button>
      <button id="confirm-upgrade" className="primary" disabled={pending} onClick={() => choose(true)}>
        {closing ? '升级、保存并关闭' : '升级并保存'}
      </button>
    </div>
  </Modal>
}

type Props = {
  candidateId: string | null
  basis: BasisView
  graph: GraphView
  selection?: Selection
  ready: boolean
  locate: (object: ObjectRef) => void
  setSelection: (next: Selection) => void
  showFeed: (unitId: string) => void
}

export function ModelBasis({ candidateId, basis, graph, selection, ready, locate, setSelection, showFeed }: Props) {
  const { rows, ids, added, removed, affected, missing } = reviewBasis(graph, basis, candidateId, selection)
  const feeds = modelFeeds(graph, basis)
  if (!candidateId) return <>
    <section>
      <h3>工程组分 <span>{graph.components.length} 项</span></h3>
      {graph.components.length ? <dl>{graph.components.map(c =>
        <div key={c.id}><dt>{c.name}</dt><dd>{c.id}</dd></div>)}</dl>
        : <p>尚未选择组分。确认物性包及组分后可填写进料。</p>}
    </section>
    <section>
      <h3>进料规格 <span>{feeds.length} 股</span></h3>
      {!feeds.length && <p>放置进料设备并连接出口后，可编辑条件与组成。</p>}
      {feeds.map(({ unit, stream, state }) =>
        <button className="basis-feed" key={unit.id} onClick={() => showFeed(unit.id)}>
          <span>{unit.tag}{stream && <small>{stream.tag}</small>}</span>
          <small>{state}</small><Icon name="flow" />
        </button>)}
    </section>
  </>

  const check = (ids: string[]) => setSelection({ candidateId, ids })
  return <>
    <section>
      <h3>工程组分 <span>已选 {ids.length} / {rows.length}</span></h3>
      <div className="component-list" role="group" aria-label="工程组分">
        {rows.map(row => <label key={row.id} data-component={row.id}>
          <input type="checkbox" checked={row.selected} disabled={!ready} onChange={e =>
            check(e.currentTarget.checked ? [...ids, row.id] : ids.filter(id => id !== row.id))} />
          <span className="component-name">{row.name}<small>{row.id}</small></span>
          <small>{row.streamIds.length ? row.streamIds.length + ' 股引用' :
            added.includes(row.id) ? '新增' : removed.includes(row) ? '移除' : '未引用'}</small>
        </label>)}
      </div>
      <div className="component-note">
        <small>显式零也属于引用</small>
        <button id="all-components" disabled={!ready || ids.length === rows.length}
          onClick={() => check(rows.map(c => c.id))}>全选</button>
      </div>
      {!ids.length && !missing.length && <p>只声明物性包，稍后再选组分。</p>}
      {!!added.length && !!feeds.length && <p>新增组分在进料中留空，需逐股填写。</p>}
      {!!removed.length && !missing.length && <p>移除未引用组分 {removed.map(c => c.name).join('、')}。</p>}
    </section>
    <section className="package-actions">
      <div id="component-warning" role="status" className="package-warning">
        {!!missing.length && <>
          {missing.map(c => c.name).join('、')} 仍被引用，请补选。定位流股会退出本次预览。
          <div className="basis-affected">{affected.map(id =>
            <button key={id} className="link" disabled={!ready} onClick={() => locate({ kind: 'stream', id })}>
              <Icon name="fit" />{id}
            </button>)}</div>
        </>}
      </div>
      <div className="row">
        <button id="discard-package" disabled={!ready}
          onClick={() => send({ command: 'discard_package', payload: { candidateId } })}>取消选择</button>
        <button id="confirm" className="primary" disabled={!ready || !!missing.length}
          onClick={() => send({ command: 'confirm_components', payload: { candidateId, componentIds: ids } })}>
          确认并应用
        </button>
      </div>
    </section>
  </>
}
