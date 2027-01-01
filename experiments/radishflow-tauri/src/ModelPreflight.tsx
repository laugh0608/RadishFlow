import type { Snapshot } from './protocol'
import { checkLabels, type CheckIssue } from './preflightProtocol'
import { phases } from './workbenchStatus'
import { endpointName } from './topologyChoices'
import { Icon } from './Icon'
import './modelPreflight.css'

const dimensions = [
  ['components', '工程组分'], ['method', '物性方法 · PR76'], ['parameters', '参数与焓模型'], ['binding', '本次运行绑定'],
] as const

type Props = {
  snapshot: Snapshot
  locateIssue: (item: CheckIssue) => void
  showPackage: () => void
  showTable: () => void
}

// Some fields only exist after a mode is selected. In that case let the
// card's normal focus rules lead to the mode buttons or invalid cell.
export function focusCheck(item: CheckIssue, feed: boolean) {
  const { field, componentId, category } = item
  let el: HTMLElement | null
  if (category === 'review') el = document.getElementById('confirm-feed-review')
  else if (field === 'mode') el = document.querySelector('[data-equipment-mode][aria-pressed=true]')
  else if (field === 'composition' && componentId) el = document.getElementById('feed-fraction-' + componentId)
  else if (field === 'pressure' || field === 'temperature' || field === 'duty') {
    const id = feed ? (field === 'pressure' ? 'feed-pressure' : 'spec-value') : 'equipment-' + field
    el = document.getElementById(id)
  } else return false
  if (!el || el.matches(':disabled')) return false
  el.focus()
  if (el instanceof HTMLInputElement) el.select()
  return true
}

export function ModelPreflight({ snapshot, locateIssue, showPackage, showTable }: Props) {
  const { controls: c, graph, result, issue } = snapshot
  const report = c.preflight
  if (!report || !graph) return null
  const { issues, status } = report
  const mode = c.mode === 'auto' ? '自动计算' : '已暂停'
  const task = c.phase !== 'idle' ? phases[c.phase] : result ? '结果已复核' : '无任务'
  const units = new Map(graph.units.map(u => [u.id, u.tag]))
  const streams = new Map(graph.streams.map(s => [s.id, s.tag]))
  return <div id="model-preflight">
    <h2><Icon name="check" />计算预检
      <span className={'badge' + (status === 'ready' ? ' ready' : '')}>{checkLabels[status]}</span>
    </h2>
    <section>
      <h3>{mode}<small role="status">{task}</small></h3>
      {c.mode === 'paused' && <p className="review-note">{c.canResume
        ? result ? '在右上角状态菜单中恢复自动计算。当前结果仍可查看。' : '点击右上角「恢复自动计算」开始复算。'
        : '处理完问题并等待任务结束后，请手动恢复自动计算。'}</p>}
      {issue && <p className="warn">{issue.message} · {issue.code}</p>}
      {result && <button onClick={showTable}>
        <Icon name="table" />查看已应用规格的结果{c.pendingDrafts > 0 && '（不含草稿）'}
      </button>}
    </section>
    <section>
      <h3>物性与组分
        <button className="link" onClick={showPackage}>核对物性包<Icon name="flow" /></button>
      </h3>
      <dl>{dimensions.map(([key, label]) => <div key={key} data-check={key}>
        <dt>{label}</dt><dd className={report[key] === 'ready' ? 'good' : 'warn'}>{checkLabels[report[key]]}</dd>
      </div>)}</dl>
      <small>仅支持内置合成包的完整四组分。可以先保存部分组分，补齐后再计算。</small>
    </section>
    <section>
      <h3>检查清单<span>{issues.length} 项待处理</span></h3>
      {!issues.length && <small>正式输入已通过预检。</small>}
      {issues.map((item, index) => {
        const { unitId, streamId, port, field, componentId, code, message, category } = item
        const target = [unitId && units.get(unitId), port && endpointName(port),
          streamId && streams.get(streamId), componentId].filter(Boolean).join(' · ')
        return <button key={JSON.stringify([code, unitId, streamId, field, componentId, port, index])}
          data-check-code={code} data-unit={unitId} data-stream={streamId} data-field={field} data-port={port}
          title={code} onClick={() => locateIssue(item)}>
          <span><small>{checkLabels[category]}{target && ' · ' + target}</small>{message}</span>
          <Icon name="flow" />
        </button>
      })}
    </section>
  </div>
}
