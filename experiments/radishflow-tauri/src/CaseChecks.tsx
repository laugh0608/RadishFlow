import type { CaseCheck } from './protocol'

const checkLabel = { ok: '通过', blocked: '阻止', notice: '提示', unknown: '未核查' }

export function CaseChecks({ checks }: { checks: CaseCheck[] }) {
  return <>
    <h3>兼容预检<span>{checks.length} 项</span></h3>
    <ul>
      {checks.map(({ label, status, detail }, i) =>
        <li key={i} className={status}>
          <b>{label}</b><span>{detail}</span>
          <strong>{checkLabel[status]}</strong>
        </li>)}
    </ul>
  </>
}
