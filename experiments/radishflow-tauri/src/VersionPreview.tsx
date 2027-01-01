import { useLayoutEffect, useRef, type KeyboardEvent } from 'react'
import { savedAt } from './caseReview'
import { CaseOriginDetails } from './CaseOriginDetails'
import { Icon } from './Icon'
import type { CaseEntry, CaseVersion, GraphView, HistoryView, VersionInputs } from './protocol'
import { comparison, feedSource, fractionIds, versionTree, type VersionNode } from './versionHistory'

export function FeedInputs({ inputs }: { inputs: VersionInputs }) {
  return <>
    <dt>F-101 进料温度</dt><dd>{inputs.feedTemperatureK} K · {feedSource(inputs.temperatureSpecified)}</dd>
    <dt>F-101 进料绝压</dt><dd>{inputs.feedPressurePa} Pa · {feedSource(inputs.pressureSpecified)}</dd>
    <dt>总摩尔流量</dt><dd>{inputs.totalMolarFlowMolS} mol/s</dd>
    <dt>总体摩尔分率</dt><dd className="version-fractions">
      {fractionIds(inputs).map(id => <span key={id}>{id}　{inputs.overallMoleFractions[id]}</span>)}
    </dd>
  </>
}

export function Differences({ left, target, right }: {
  left: CaseVersion, target: string, right: VersionInputs
}) {
  const rows = comparison(left.inputs, right)
  const count = rows.filter(row => row.changed).length
  return <table className="version-diff" aria-label={'V' + left.number + ' 与' + target + '的输入对比'}>
    <thead><tr>
      <th scope="col" aria-live="polite">{count ? count + ' 项差异' : '正式输入相同'}</th>
      <th scope="col">V{left.number}</th><th scope="col">{target}</th>
    </tr></thead>
    <tbody>{rows.map(row => <tr className={row.changed ? 'changed' : ''} key={row.field}>
      <th scope="row">{row.label}{row.changed && <span aria-label="有差异"> Δ</span>}</th>
      <td>{row.left}</td><td>{row.right}</td>
    </tr>)}</tbody>
  </table>
}

export function moveVersion(event: KeyboardEvent, index: number, last: number, choose: (index: number) => void) {
  if (event.altKey || event.ctrlKey || event.metaKey || event.nativeEvent.isComposing || event.keyCode === 229) return
  let next: number
  switch (event.key) {
    case 'ArrowLeft': case 'ArrowUp': next = Math.max(0, index - 1); break
    case 'ArrowRight': case 'ArrowDown': next = Math.min(last, index + 1); break
    case 'Home': next = 0; break
    case 'End': next = last; break
    default: return
  }
  event.preventDefault()
  choose(next)
}

function FixedInputs({ graph, history }: { graph: GraphView, history: HistoryView }) {
  return <div className="version-fixed">
    <h3>模板固定项 <span>各版本相同</span></h3>
    <div>设备与物流　{[...graph.units, ...graph.streams].map(o => o.tag).join(' · ')}</div>
    <div>工程组分　{graph.components.map(c => c.name + ' (' + c.id + ')').join(' / ')}</div>
    <div>物性方法　PR76 · 内置合成包 {history.packageVersion}　基本单位　K / Pa / mol/s / W</div>
    <div>此模板未记录画布布局。版本不含计算结果、未应用草稿或待确认的物性包。</div>
  </div>
}

export function VersionTree<T extends VersionNode>({ history, selected, choose, disabled }: {
  history: { versions: T[], baseSnapshotId: string }, selected: T, choose: (version: T) => void, disabled?: boolean
}) {
  const tree = versionTree(history.versions)
  const treeRef = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    if (treeRef.current?.closest('dialog[open]')) {
      treeRef.current.querySelector<HTMLButtonElement>('[aria-pressed=true]')?.focus()
    }
  }, [selected.snapshotId])
  return <div className="version-tree" ref={treeRef} role="group" aria-label="历史分支">
    <h3>历史分支 <span>{tree.length} 个版本</span></h3>
    {tree.map(({ version, parent, depth }, index) => {
      const base = version.snapshotId === history.baseSnapshotId
      const name = version.name || (parent === undefined ? '初始版本' : '未命名')
      return <button key={version.snapshotId} data-version={version.number} disabled={disabled} aria-pressed={version === selected}
        tabIndex={version === selected ? 0 : -1} style={{ paddingLeft: 12 + Math.min(depth, 5) * 15 }}
        aria-label={'V' + version.number + ' ' + name + (base ? ' · 工作基线' : '') +
          (version.canExportV1 === false ? ' · 不支持 v1 交付' : '')}
        onKeyDown={e => moveVersion(e, index, tree.length - 1, next => choose(tree[next].version))}
        onClick={() => choose(version)} title={name}>
        <div className="grow">
          <div className="row">{depth > 0 && <i />}<b>V{version.number}</b>
            <small>{parent === undefined ? '起点' : '来自 V' + parent}</small>
            {version.canExportV1 === false && <small className="version-warning">不支持 v1 交付</small>}
            {base && <span className="version-tag">工作基线</span>}</div>
          <span className="version-name" dir="auto">{name}</span>
        </div>
      </button>
    })}
  </div>
}

type PreviewProps = {
  active: CaseEntry
  history: HistoryView
  graph: GraphView
  selected: CaseVersion
  choose: (version: CaseVersion) => void
  dirty: boolean
  comparisonId?: string
  setComparisonId: (id?: string) => void
}

export function VersionPreview({ history, active, graph, selected, choose, dirty, comparisonId,
  setComparisonId }: PreviewProps) {
  const other = history.versions.find(v => v.snapshotId === comparisonId)
  const compare = [undefined, ...history.versions.filter(v => v !== selected)]
  const preview = useRef<HTMLDivElement>(null)
  function select(version: CaseVersion) {
    if (version === other) setComparisonId(selected.snapshotId)
    choose(version)
  }
  useLayoutEffect(() => {
    preview.current?.scrollTo(0, 0)
  }, [selected.snapshotId])
  return <div className="version-browser">
    <VersionTree history={history} selected={selected} choose={select} />
    <div className="version-preview" ref={preview} role="region" tabIndex={0} aria-label="只读预览">
      <h2><span className="version-tag">只读预览</span>V{selected.number}
        <bdi>{selected.name}</bdi></h2>
      <small>{savedAt(selected.createdAtMs)}　创建软件 {selected.softwareVersion ?? '未知'} · 写入软件 {
        selected.writtenWithVersion ?? '未知'}</small>
      {selected.number === 0 && <CaseOriginDetails entry={active} />}
      {selected.note && <div className="version-note" dir="auto">{selected.note}</div>}
      <div className="version-compare" role="group" aria-label="选择对比对象">
        <small>对比</small>
        {compare.map((version, index) => {
          const label = version ? 'V' + version.number : '当前输入'
          return <button key={version?.snapshotId ?? 'current'} aria-label={'对比' + (version ? ' ' : '') + label}
            aria-pressed={version === other} tabIndex={version === other ? 0 : -1}
            title={version?.name ?? '工作副本中已应用的正式输入'}
            onClick={() => setComparisonId(version?.snapshotId)}
            onKeyDown={e => moveVersion(e, index, compare.length - 1, next => {
              e.currentTarget.parentElement?.querySelectorAll('button')[next]?.focus()
              setComparisonId(compare[next]?.snapshotId)
            })}>{version === other && <Icon name="check" />}{label}</button>
        })}
      </div>
      <Differences left={selected} target={other ? 'V' + other.number : dirty ? '当前输入（未保存）' : '当前输入'}
        right={other?.inputs ?? history.current} />
      <FixedInputs graph={graph} history={history} />
      <details>
        <summary>版本摘要与参数指纹</summary>
        <div>V{selected.number} · SHA-256 <code>{selected.sha256}</code></div>
        {other && <div>V{other.number} · SHA-256 <code>{other.sha256}</code></div>}
        <div>内置包参数 <code>{history.payloadFingerprint}</code></div>
      </details>
    </div>
  </div>
}
