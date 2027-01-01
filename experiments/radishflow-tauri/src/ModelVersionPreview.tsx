import { useLayoutEffect, useRef } from 'react'
import { savedAt } from './caseReview'
import { diagramObjects, type ObjectRef } from './diagramObjects'
import { Icon } from './Icon'
import type { ModelDifference, ModelHistory, ModelSummary, ModelVersion } from './modelHistory'
import type { GraphView } from './protocol'
import { moveVersion, VersionTree } from './VersionPreview'

type Jump = (object: ObjectRef) => void

export function ModelDifferences({ left, target, rows, graph, locate }: {
  left: string, target: string, rows: ModelDifference[], graph: GraphView, locate?: Jump
}) {
  const groups = new Map<string, ModelDifference[]>()
  for (const row of rows) {
    if (!groups.has(row.group)) groups.set(row.group, [])
    groups.get(row.group)!.push(row)
  }
  // An ID can name both a unit and a stream. Only the current graph may
  // supply navigation targets, including the current stream attachment.
  const objects = new Map(diagramObjects(graph).map(o => [o.kind + '/' + o.id, o]))
  return <table className="version-diff model-diff" aria-label={left + ' 与' + target + '的输入对比'}>
    <thead><tr>
      <th scope="col" aria-live="polite">{rows.length ? rows.length + ' 项差异' : '正式输入相同'}</th>
      <th scope="col">{left}</th><th scope="col">{target}</th>
    </tr></thead>
    {[...groups].map(([group, changes]) => <tbody key={group}>
      <tr><th scope="rowgroup" colSpan={3}>{group} <small>{changes.length} 项</small></th></tr>
      {changes.map((row, index) => {
        const key = row.unitId ? 'unit/' + row.unitId : row.streamId ? 'stream/' + row.streamId : null
        const object = key && objects.get(key)
        return <tr className="changed" key={index} data-unit-id={row.unitId} data-stream-id={row.streamId}>
          <th scope="row">
            {object && locate
              ? <button title={'定位当前工程中的 ' + object.tag} onClick={() => locate(object)}>
                {row.label}<Icon name="focus" /></button>
              : row.label}
            {locate && key && !object && <small>当前工程中无此对象</small>}
          </th>
          <td>{row.before ?? '未设置'}</td><td>{row.after ?? '未设置'}</td>
        </tr>
      })}
    </tbody>)}
  </table>
}

function Dependency({ label, inputs, sha }: { label: string, inputs: ModelSummary, sha?: string }) {
  return <div className="model-dependency">
    <b>{label}</b> · {inputs.methodId} / {inputs.methodVersion}
    <div>{inputs.unitCount} 台设备 · {inputs.streamCount} 股物流 · 组分 {inputs.componentIds.join('、') || '未选择'}</div>
    <div>待复核的流股　{inputs.reviewStreams.join('、') || '无'}</div>
    {inputs.packageId ? <>
      <div>所需物性包　{inputs.packageId} · {inputs.packageVersion}</div>
      <code>{inputs.payloadFingerprint}</code>
    </> : <div>尚未声明物性包</div>}
    {sha && <div>工程 SHA-256 <code>{sha}</code></div>}
  </div>
}

export function LayoutNotice({ version }: { version: ModelVersion }) {
  if (!version.number) return <>空白初始版本</>
  if (version.layout === 'available') return <>已保存布局</>
  return <span className="version-warning">布局{version.layout === 'missing' ? '缺失' : '损坏'}，切换后会重新排列设备</span>
}

type Props = {
  history: ModelHistory
  graph: GraphView
  selected: ModelVersion
  rightId: string
  choose: (leftId: string, rightId: string) => void
  dirty: boolean
  savedSha?: string | null
  rows?: ModelDifference[]
  locate: Jump
  working: boolean
}

export function ModelVersionPreview({ history, graph, selected, rightId, choose, dirty, savedSha, rows, locate, working }: Props) {
  const other = history.versions.find(v => v.snapshotId === rightId)
  const target = other ? 'V' + other.number : rightId === 'saved' ? '上次保存' : dirty ? '当前输入（未保存）' : '当前输入'
  const right = other?.inputs ?? (rightId === 'saved' ? history.saved : history.current)
  const left = working ? '上次保存' : 'V' + selected.number
  const differences = <>
    {rows && <ModelDifferences left={left} target={target} graph={graph} rows={rows} locate={locate} />}
    <div className="version-fixed">只比较正式输入和来源复核，数值沿用 SI 单位。布局、草稿与计算结果不参与比较。</div>
    <details>
      <summary>输入摘要、依赖与参数指纹</summary>
      <Dependency label={left} inputs={working ? history.saved : selected.inputs}
        sha={working ? savedSha ?? undefined : selected.sha256} />
      <Dependency label={target} inputs={right} sha={other?.sha256 ?? (rightId === 'saved' ? savedSha ?? undefined : undefined)} />
    </details>
  </>
  const pane = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => pane.current?.scrollTo(0, 0), [selected.snapshotId, working])
  if (working) return <div className="version-preview" role="region" tabIndex={0} aria-label="工作副本对比">
    <h2><span className="version-tag">只读对比</span>上次保存与当前正式输入</h2>
    <small>左侧为磁盘中的工作副本，右侧为当前工程中已应用的输入。</small>
    {differences}
  </div>
  const options = [
    { id: 'current', label: '当前输入', title: '工作副本中已应用的正式输入', number: 'current' },
    { id: 'saved', label: '上次保存', title: '磁盘上的工作副本', number: 'saved' },
    ...history.versions.filter(v => v !== selected).map(v => ({
      id: v.snapshotId, label: 'V' + v.number, title: v.name, number: v.number,
    })),
  ]
  return <div className="version-browser">
    <VersionTree history={history} selected={selected}
      choose={v => choose(v.snapshotId, rightId === v.snapshotId ? selected.snapshotId : rightId)} />
    <div className="version-preview" ref={pane} role="region" tabIndex={0} aria-label="只读预览">
      <h2><span className="version-tag">只读预览</span>V{selected.number} <bdi>{selected.name}</bdi></h2>
      <small>{savedAt(selected.createdAtMs)}　建版 {selected.softwareVersion} · 写入 {selected.writtenWithVersion}</small>
      {selected.note && <div className="version-note" dir="auto">{selected.note}</div>}
      <div className="model-summary">
        <b>{selected.inputs.unitCount}</b> 台设备　<b>{selected.inputs.streamCount}</b> 股物流
        {'　'}<b>{selected.inputs.componentIds.length}</b> 个组分　·　<LayoutNotice version={selected} />
        <div>{selected.inputs.packageId ? 'PR76 · ' + selected.inputs.packageId + ' · ' +
          selected.inputs.packageVersion : 'PR76 · 尚未声明物性包'}
          {!!selected.inputs.reviewStreams.length &&
            <span className="version-warning">　{selected.inputs.reviewStreams.length} 股待复核</span>}</div>
      </div>
      <div className="version-compare" role="group" aria-label="选择对比对象">
        <small>对比</small>
        {options.map(({ id, label, title, number }, i) =>
          <button key={id} data-version={number} title={title} aria-label={'对比 ' + label}
            aria-pressed={rightId === id} tabIndex={rightId === id ? 0 : -1}
            onClick={() => choose(selected.snapshotId, id)}
            onKeyDown={e => moveVersion(e, i, options.length - 1, next => {
              e.currentTarget.parentElement?.querySelectorAll('button')[next]?.focus()
              choose(selected.snapshotId, options[next].id)
            })}>{rightId === id && <Icon name="check" />}{label}</button>)}
      </div>
      {differences}
    </div>
  </div>
}
