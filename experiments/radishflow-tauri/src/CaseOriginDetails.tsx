import type { CaseEntry, DeliveryReport } from './protocol'

type Versions = Pick<DeliveryReport, 'caseSoftwareVersion' | 'snapshotSoftwareVersion' | 'writtenWithVersion' | 'exportedWithVersion'>

export function Software({ versions }: { versions: Versions }) {
  return <>
    <dt>创建软件</dt><dd>{versions.caseSoftwareVersion ?? '未知'}</dd>
    <dt>建版软件</dt><dd>{versions.snapshotSoftwareVersion ?? '未知'}</dd>
    <dt>写入软件</dt><dd>{versions.writtenWithVersion ?? '未知'}</dd>
    <dt>导出软件</dt><dd>{versions.exportedWithVersion}</dd>
  </>
}

export function DirectSource({ caseId, caseName, snapshotId, number }: {
  caseId: string, caseName: string, snapshotId: string, number: number
}) {
  return <dl>
    <dt>案例名称</dt><dd dir="auto">{caseName}</dd>
    <dt>案例 ID</dt><dd className="case-id">{caseId}</dd>
    <dt>版本编号</dt><dd>V{number}</dd>
    <dt>快照 ID</dt><dd className="case-id">{snapshotId}</dd>
  </dl>
}

// The immutable provenance belongs to this case. It does not require a live source.
export function CaseOriginDetails({ entry }: { entry: CaseEntry }) {
  const { origin, externalOrigin: external } = entry
  if (external) return <details className="case-origin">
    <summary>V0 来自外部副本{external.source.mode === 'direct' && <> · 发送方声明
      <bdi>{external.source.caseName}</bdi> · V{external.source.number}</>}</summary>
    {external.source.mode === 'direct' && <DirectSource {...external.source} />}
    <dl>
      <Software versions={external} />
      <dt>交付件</dt><dd className="case-id">{external.fileSha256}</dd>
      <dt>清单</dt><dd className="case-id">{external.manifestSha256}</dd>
      <dt>工程原文</dt><dd className="case-id">{external.projectSha256}</dd>
    </dl>
    <small>接收时核验的 SHA-256 摘要仅用于比对内容。来源记录不授予原案例访问权。</small>
  </details>
  if (!origin) return null
  return <details className="case-origin">
    <summary>V0 复刻自 <bdi>{origin.caseName}</bdi> · V{origin.number}</summary>
    <dl>
      <dt>源案例 ID</dt><dd className="case-id">{origin.caseId}</dd>
      <dt>源版本 ID</dt><dd className="case-id">{origin.snapshotId}</dd>
      <dt>建版软件</dt><dd>{origin.softwareVersion ?? '未知'}</dd>
      <dt>写入软件</dt><dd>{origin.writtenWithVersion ?? '未知'}</dd>
      <dt>SHA-256</dt><dd className="case-id">{origin.sha256}</dd>
    </dl>
  </details>
}
