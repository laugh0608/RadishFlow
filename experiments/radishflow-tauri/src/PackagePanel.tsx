import { useLayoutEffect, useRef } from 'react'
import { ModelBasis } from './ModelBasis'
import type { ObjectRef } from './diagramObjects'
import { send } from './connection'
import { reviewComponents, type Selection } from './componentSelection'
import type { Snapshot } from './protocol'
import { workbenchStatus } from './workbenchStatus'
import './packagePanel.css'

export type PackageDraft = { selection?: Selection, setSelection: (next?: Selection) => void }

export function PackagePanel({ snapshot, pending, selection, setSelection, locate, showFeed }: PackageDraft & {
  snapshot: Snapshot, pending?: boolean, locate: (object: ObjectRef) => void, showFeed: (unitId: string) => void
}) {
  const { graph, controls: c, package: { bound, candidate, candidateId } } = snapshot
  const info = candidate ?? bound
  const panel = useRef<HTMLDivElement>(null)
  const previous = useRef(candidateId)
  useLayoutEffect(() => {
    if (previous.current === candidateId) return
    previous.current = candidateId
    const active = document.activeElement
    if (active === document.body || panel.current?.contains(active)) {
      const target = panel.current?.querySelector<HTMLElement>(candidateId ? 'input:enabled' : '#select:enabled')
      // On automatic runs the selector stays disabled until after verification.
      const close = panel.current?.closest('#tray')?.querySelector<HTMLElement>('.dismiss')
      const next = target ?? close
      next?.focus()
    }
  }, [candidateId])
  if (!graph) return null
  const ready = !pending && c.canSelectPackage
  const reviewing = candidate && candidateId
  return <div className="package-panel" ref={panel}>
    <h2>物性与组分 <span className={candidate || !bound ? 'badge' : 'badge ready'}>
      {candidate ? '待确认' : bound ? '已绑定' : c.basis && graph.propertyPackageId ? '待重验' : '待选择'}
    </span></h2>
    <section>
      <h3>PR76 · 四组分合成包 <span>内置</span></h3>
      {info ? <>
        <strong className="pkg">{info.packageId}</strong>
        <details>
          <summary>版本 {info.version} · {info.hasEnthalpy ? '含焓模型' : '未提供焓模型'} · 查看指纹</summary>
          <small>来源 · {info.source === 'local-bundled' ? '本地合成样例' : info.source}</small>
          <code>{info.fingerprint}</code>
        </details>
      </> : <p>Peng–Robinson 1976。随应用提供，仅供流程演示。先核对组分，确认后才会绑定。</p>}
      {c.basis ? <p className="review-note">
        {!bound && graph.propertyPackageId ? '工程已声明内置物性包，请重新确认。' : info ? '仅供流程演示。' : ''}
        可保存部分组分。计算需选齐四项，并在每股进料中填写全部组成，包括零值。
        {c.mode === 'paused' && '预检通过后需手动恢复计算。'}
      </p> : c.reviewingSaved && <p className="review-note">
        查阅副本 · {bound && !candidate ? '已确认' : '请重新确认'}，需手动恢复计算。
      </p>}
      {!reviewing && <button id="select" className={bound ? '' : 'primary'} disabled={!ready}
        onClick={() => send({ command: 'select_package' })}>
        {c.phase === 'checking' ? '检查内置包…' : c.basis && bound ? '调整工程组分' :
          c.basis && graph.propertyPackageId ? '重新确认内置物性包' : bound ? '重新选择物性包' : '选择内置物性包'}
      </button>}
      {c.pendingDrafts > 0 && <p className="package-warning">请先应用或放弃规格草稿。</p>}
    </section>
    {c.basis ? <ModelBasis graph={graph} basis={c.basis} selection={selection} ready={ready}
      setSelection={setSelection} candidateId={candidateId} locate={locate} showFeed={showFeed} /> :
      <SampleComponents snapshot={snapshot} pending={pending} selection={selection} setSelection={setSelection} />}
  </div>
}

function SampleComponents({ snapshot, pending, selection, setSelection }: PackageDraft & {
  snapshot: Snapshot, pending?: boolean
}) {
  const { graph, controls: c, package: { bound, candidate, candidateId } } = snapshot
  const panel = useRef<HTMLDivElement>(null)
  if (!graph) return null
  const info = candidate ?? bound
  const { rows, ids, warning, matching, feed } = reviewComponents(graph, info, candidateId, selection)
  const reviewing = candidate && candidateId
  const feedName = feed?.tag ?? '进料'
  const ready = !pending && c.canSelectPackage
  return <>
    <section>
      <h3>工程组分 <span>{reviewing ? '已选 ' + ids.length + ' / ' + rows.length :
        feedName + ' · 进料组成'}</span></h3>
      <div ref={panel} className="component-list" role="group" aria-label="工程组分">
        {rows.map(row => <label key={row.id} data-component={row.id}>
          {reviewing && <input type="checkbox" checked={row.selected && row.available}
            disabled={!ready || !row.available} onChange={e => setSelection({
              candidateId: reviewing, ids: e.target.checked ? [...ids, row.id] : ids.filter(id => id !== row.id),
            })} />}
          <span className="component-name">{row.name}<small>{row.id}</small></span>
          {info && <small className={row.available ? 'match' : 'package-warning'}>
            {row.available ? '已匹配' : '缺失'}</small>}
          <span>{row.fraction == null ? '—' : (100 * row.fraction).toFixed(1) + '%'}</span>
        </label>)}
      </div>
      <div className="component-note">
        <small>{feedName} · 进料摩尔分率</small>
        {reviewing && <button id="all-components" disabled={!ready || !matching || !warning}
          onClick={() => {
            setSelection(undefined)
            panel.current?.querySelector<HTMLInputElement>('input:not(:checked)')?.focus()
          }}>全选</button>}
      </div>
    </section>
    {feed?.feed && <section>
      <h3>进料条件 <span>Peng–Robinson 1976</span></h3>
      <dl>
        <dt>温度</dt><dd>{feed.feed.temperatureK} K</dd>
        <dt>绝压</dt><dd>{feed.feed.pressurePa / 1000} kPa</dd>
        <dt>摩尔流量</dt><dd>{feed.feed.totalMolarFlowMolS} mol/s</dd>
      </dl>
    </section>}
    {(reviewing || warning) && <section className="package-actions">
      <div id="component-warning" role="status" className="package-warning">{warning}</div>
      {reviewing && <div className="row">
        <button id="discard-package" disabled={pending || c.phase !== 'idle'}
          onClick={() => send({ command: 'discard_package', payload: { candidateId: reviewing } })}>取消选择</button>
        <button id="confirm" className="primary" disabled={!ready || !matching || !!warning}
          onClick={() => send({ command: 'confirm_components', payload: { candidateId: reviewing, componentIds: ids } })}>
          {workbenchStatus(snapshot).confirmation}
        </button>
      </div>}
    </section>}
  </>
}
