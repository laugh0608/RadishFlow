import type { Snapshot } from './protocol'
import type { Checkpoint, VaporView } from './vaporDesign'

function checkpoint(p: Checkpoint) {
  const stage = {
    load: '装配物性包', probe: '试算负荷', search: '搜索区间', verifySearch: '核对搜索依据',
    replay: '复算候选', verifyReplay: '核对复算依据', receive: '接收前复核',
  }[p.kind]
  return 'dutyW' in p ? stage + ' · ' + p.dutyW + ' W' : stage
}

export function VaporStatus({ task, snapshot }: { task: VaporView, snapshot: Snapshot }) {
  const { progress: p, failure: f } = task
  if (p) return <section className="vapor-progress" role="status" aria-atomic="true">
    <strong>{checkpoint(p.stage)}</strong><span>已计算 {p.completed} 个样点</span>
    {p.last && <small>上个样点 {p.last.dutyW} W　残差 {p.last.residualMolS.toExponential(3)} mol/s</small>}
  </section>
  if (!f) return null
  const x = f.diagnostic
  const tags = (ids: string[], rows?: { id: string, tag: string }[]) =>
    ids.map(id => rows?.find(r => r.id === id)?.tag || id).join('、')
  return <details className="vapor-diagnostic" open>
    <summary>{checkpoint(f.stage)}{f.samples !== null && ' · 已计算 ' + f.samples + ' 个样点'}</summary>
    <dl>
      <dt>诊断码</dt><dd>{x.code}</dd>
      <dt>设备</dt><dd>{tags(x.unitIds, snapshot.graph?.units)}</dd>
      <dt>流股</dt><dd>{tags(x.streamIds, snapshot.graph?.streams)}</dd>
      {x.componentIds.length > 0 && <><dt>组分</dt><dd>{x.componentIds.join('、')}</dd></>}
    </dl>
  </details>
}
