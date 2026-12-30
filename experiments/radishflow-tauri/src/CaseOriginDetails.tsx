import type { CaseOrigin } from './protocol'

// The immutable provenance belongs to this case. It does not require a live source.
export function CaseOriginDetails({ origin }: { origin: CaseOrigin }) {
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
