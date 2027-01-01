import { useLayoutEffect, useState } from 'react'
import { CaseChecks } from './CaseChecks'
import { DirectSource, Software } from './CaseOriginDetails'
import { exclusions, exportIssue, exportVersion, passes } from './caseDelivery'
import { send } from './connection'
import { Icon } from './Icon'
import { ImportReview } from './ImportReview'
import { Modal } from './Modal'
import type { CaseEntry, CaseVersion, Controls, DeliveryReport, DeliveryView, LibraryView, VersionInputs } from './protocol'
import { duty } from './versionHistory'
import { FeedInputs, VersionTree } from './VersionPreview'
import './versionHistory.css'
import './delivery.css'

type Props = {
  library: LibraryView
  delivery: DeliveryView
  initialId?: string
  locate?: (caseId: string) => void
  controls: Controls
  busy: boolean
  message: string | null
}

function Inputs({ inputs }: { inputs: VersionInputs }) {
  return <>
    <dt>E-101 热负荷</dt><dd>{duty(inputs.heaterDutyW)}</dd>
    <FeedInputs inputs={inputs} />
    <dt>物性包声明</dt><dd>{inputs.propertyPackageId ?? '未声明，仍需核对内置包'}</dd>
  </>
}

function Privacy() {
  return <p className="version-warning">正文保留工程内部标识、名称、时间、工况和配方。隐藏案例身份也无法保证匿名。
    文件名也可能透露身份，请核对后再交付。</p>
}

function Scope() {
  return <p>仅携带一个冻结版本的工程原文、软件版本与依赖清单。
    不含版本标题和备注、历史、工作副本、草稿、计算结果、物性包文件、参数库或授权。</p>
}

function Selection({ entry, selected, controls, software, packageVersion, busy, disclose, change }: {
  entry: CaseEntry, selected: CaseVersion, controls: Controls, software: string, packageVersion: string,
  busy: boolean, disclose: boolean, change: (value: boolean) => void
}) {
  const omitted = exclusions(entry, controls)
  const issue = exportIssue(selected)
  return <div className="version-preview" role="region" aria-label="导出内容与来源披露" tabIndex={0}>
    <h3 aria-live="polite">指定版本 V{selected.number}<span>{issue ? '无法导出' : '接收方须预检'}</span></h3>
    {issue && <p className="version-warning" role="alert">{issue}仍可在本机继续工作或复刻。</p>}
    {!!omitted.length && <p className="version-warning">不含{omitted.join('、')}。
      {!issue && '如需带出，请先处理草稿并另存为兼容版本。'}</p>}
    <dl>
      <Inputs inputs={selected.inputs} />
      <dt>所需依赖</dt><dd>PR76 v1 · 内置四组分合成包 {packageVersion}</dd>
      <Software versions={{ caseSoftwareVersion: entry.softwareVersion, snapshotSoftwareVersion: selected.softwareVersion,
        writtenWithVersion: selected.writtenWithVersion, exportedWithVersion: software }} />
    </dl>
    <Scope />
    <div className="case-origin">
      <label>
        <input id="disclose-source" type="checkbox" disabled={busy || !!issue} checked={disclose}
          onChange={event => change(event.currentTarget.checked)} />
        披露直接来源
      </label>
      {disclose ? <DirectSource caseId={entry.caseId} caseName={entry.name}
        snapshotId={selected.snapshotId} number={selected.number} /> :
        <small>默认隐藏案例名称、案例 ID、快照 ID 和版本编号。</small>}
    </div>
    <Privacy />
  </div>
}

function Report({ report, destination, confirmation }: {
  report: DeliveryReport
  destination?: Extract<DeliveryView, { kind: 'destination' }>
  confirmation?: Extract<DeliveryView, { kind: 'import_confirmation' }>
}) {
  const { source, inputs } = report
  return <div className="case-scroll" role="region" aria-label="交付内容和兼容预检" tabIndex={0}>
    {destination ? <>
      <div className="review-note">指定版本 V{destination.number}　·　最终文件名　<bdi>{destination.fileName}</bdi></div>
      {destination.overwrite && <p role="alert">同名文件已存在，确认覆盖后将替换原文件。</p>}
    </> : <div className={passes(report) ? 'review-note' : 'version-warning'} role="status">
      {passes(report) ? '本机兼容预检通过' : '本机兼容预检未通过，请核对下方明细。'}
    </div>}
    {confirmation && <>
      <p>{confirmation.another ? '保留已有副本，另建独立案例' : '新建独立案例'} <bdi>{confirmation.name}</bdi> · V0</p>
      <p>导入后先暂停查阅。请重新确认物性包与组分，再手动恢复计算。</p>
      <Scope />
    </>}
    <div className="case-origin">
      {source.mode === 'hidden' ? (destination ? '隐藏案例身份' : '来自外部副本 · 已隐藏案例身份') : <>
        <b>{destination ? '将披露直接来源' : '直接来源 · 发送方声明'}</b>
        <DirectSource {...source} />
      </>}
    </div>
    {destination && <><Scope /><Privacy /></>}
    <dl>
      {inputs && <Inputs inputs={inputs} />}
      <Software versions={report} />
    </dl>
    <details>
      <summary>核对 SHA-256 摘要</summary>
      <dl>
        <dt>交付件</dt><dd className="case-id">{report.fileSha256}</dd>
        <dt>工程原文</dt><dd className="case-id">{report.projectSha256}</dd>
      </dl>
      <small>摘要用于检测内容变化，无法证明作者或授权。</small>
    </details>
    <CaseChecks checks={report.checks} />
  </div>
}

const titles = {
  preview: '导出案例', destination: '确认导出', exported: '导出完成',
  inspection: '交付件预检', import_confirmation: '确认导入',
}

export function DeliveryDialog({ library, delivery, initialId, controls, busy, message, locate }: Props) {
  const [snapshotId, select] = useState(initialId)
  const [disclose, change] = useState(false)
  const { kind } = delivery
  const preview = kind === 'preview' ? delivery : undefined
  const entry = preview && (library.active ?? library.entries.find(item => item.caseId === preview.caseId))
  const selected = preview && entry?.caseId === preview.caseId && exportVersion(preview.history, snapshotId)
  const destination = kind === 'destination' ? delivery : undefined
  const confirmation = kind === 'import_confirmation' ? delivery : undefined
  const inspection = kind === 'inspection' && locate && passes(delivery.report) ? delivery : undefined
  const receiving = kind === 'inspection' || kind === 'import_confirmation'
  const expired = preview && !selected
  const alternative = preview && selected && exportIssue(selected) && (
    preview.history.versions.some(v => v.canExportV1) ? '可在历史分支中另选兼容版本。' : '本案例暂无可导出的版本。'
  )
  const hint = confirmation ? (locate ? '仅复制版本输入并保留来源记录，不改动原件。' : '请取消后从首页重新导入。') :
    kind === 'inspection' ? '仅预检，不创建案例或启动计算。' :
      destination ? '接收方须预检。更改来源或位置请取消后重选。' : '接收方须预检。'
  function dismiss() {
    if (!busy) send({ command: 'dismiss_delivery' })
  }
  useLayoutEffect(() => {
    if (busy) return
    // Never make Return create a case or overwrite a file by default.
    const target = selected ? '.version-tree [aria-pressed=true]' :
      kind === 'destination' || receiving ? '.case-scroll' : '#dismiss-delivery'
    document.querySelector<HTMLElement>('dialog.delivery ' + target)?.focus()
  }, [busy, kind, selected && selected.snapshotId])
  return <Modal titleId="delivery-title" className={'versions delivery' + (preview ? ' browser' : '')} cancel={dismiss}>
    <div className="version-header">
      <h2 id="delivery-title"><Icon name={receiving ? 'file' : 'save'} />
        {kind === 'inspection' && locate ? '导入案例' : titles[kind]}
      </h2>
      <span className="grow version-name" dir="auto">{entry?.name}</span>
      <span className="version-tag">单版本 · .rfcase.json</span>
    </div>
    {preview && selected && entry && <div className="version-browser">
      <VersionTree history={preview.history} selected={selected} disabled={busy} choose={version => {
        if (version.snapshotId !== selected.snapshotId) {
          change(false)
          select(version.snapshotId)
        }
      }} />
      <Selection key={selected.snapshotId} entry={entry} selected={selected} controls={controls}
        software={library.softwareVersion} packageVersion={preview.history.packageVersion}
        busy={busy} disclose={disclose} change={change} />
    </div>}
    {expired && <div role="alert">选定的版本已失效，请取消后重新查看版本。</div>}
    {(kind === 'destination' || receiving) && <Report key={kind} report={delivery.report}
      destination={destination} confirmation={confirmation} />}
    {kind === 'exported' && <div className="version-preview">
      <p role="status">已导出 <bdi>{delivery.fileName}</bdi></p>
      {delivery.warning && <p role="alert">{delivery.warning}</p>}
    </div>}
    {inspection?.import && locate ? <ImportReview key={inspection.import.inspectionId} library={library}
      report={inspection.report} plan={inspection.import} busy={busy} message={message} locate={locate} dismiss={dismiss} /> :
    <div className="version-footer">
      <small className={'grow' + (message || alternative ? ' version-warning' : '')} role="status">
        {busy ? '正在处理…' : message || alternative || hint}
      </small>
      <button id="dismiss-delivery" disabled={busy} onClick={dismiss}>
        {kind === 'inspection' ? '关闭' : kind === 'exported' ? '完成' : '取消'}
      </button>
      {preview && selected && <button id="choose-export" className="primary" disabled={busy || selected.canExportV1 !== true}
        onClick={() => send({ command: 'choose_export', payload: {
          exportId: preview.exportId, snapshotId: selected.snapshotId, disclose,
        } })}>选择保存位置…</button>}
      {destination && <button id="confirm-export" className="primary" disabled={busy || !passes(destination.report)}
        onClick={() => send({ command: 'confirm_export', payload: { confirmationId: destination.confirmationId } })}>
        {destination.overwrite ? '确认覆盖' : '确认导出'}
      </button>}
      {confirmation && locate && <button id="confirm-import" className="primary"
        disabled={busy || !library.loaded || !passes(confirmation.report)}
        onClick={() => send({ command: 'confirm_import', payload: { confirmationId: confirmation.confirmationId } })}>
        {confirmation.another ? '确认另建并查阅' : '确认导入并查阅'}
      </button>}
    </div>}
  </Modal>
}
