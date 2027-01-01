import type { CaseVersion, HistoryView, Snapshot, VersionInputs } from './protocol.ts'

export type VersionNode = Pick<CaseVersion, 'snapshotId' | 'parentSnapshotId' | 'number' | 'name'> & { canExportV1?: boolean }

export function versionTree<T extends VersionNode>(versions: T[]) {
  const children = new Map<string | null, T[]>()
  for (const version of versions) {
    const id = version.parentSnapshotId
    if (!children.has(id)) children.set(id, [])
    children.get(id)!.push(version)
  }
  type Row = { version: T, parent?: number, depth: number }
  const stack: Row[] = []
  const tree: Row[] = []
  function append(parent: T | undefined, depth: number) {
    const list = children.get(parent?.snapshotId ?? null) ?? []
    for (let i = list.length - 1; i >= 0; i--) {
      stack.push({ version: list[i], parent: parent?.number, depth })
    }
  }
  append(undefined, 0)
  while (stack.length) {
    const row = stack.pop()!
    tree.push(row)
    append(row.version, row.depth + 1)
  }
  return tree
}

export function duty(watts: number) {
  const kw = watts / 1000
  return watts !== 0 && kw * 1000 === watts && Math.abs(kw) >= 1 ? kw + ' kW' : watts + ' W'
}

export function feedSource(specified: boolean) {
  return specified ? '显式指定' : '沿用 S-01'
}

export function fractionIds(...inputs: VersionInputs[]) {
  return [...new Set(inputs.flatMap(input => Object.keys(input.overallMoleFractions)))].sort()
}

export function comparison(left: VersionInputs, right: VersionInputs) {
  function row<K extends keyof VersionInputs>(field: K, label: string, display: (v: VersionInputs[K]) => string) {
    return { field, label, left: display(left[field]), right: display(right[field]), changed: left[field] !== right[field] }
  }
  function fraction(id: string) {
    const a = left.overallMoleFractions[id]
    const b = right.overallMoleFractions[id]
    return {
      field: 'overallMoleFractions.' + id, label: id + ' 摩尔分率',
      left: a == null ? '缺失' : String(a), right: b == null ? '缺失' : String(b), changed: a !== b,
    }
  }
  return [
    row('heaterDutyW', 'E-101 热负荷', duty),
    row('feedTemperatureK', 'S-01 进料温度', v => v + ' K'),
    row('temperatureSpecified', 'F-101 温度来源', feedSource),
    row('feedPressurePa', 'S-01 进料绝压', v => v + ' Pa'),
    row('pressureSpecified', 'F-101 压力来源', feedSource),
    row('totalMolarFlowMolS', 'S-01 总摩尔流量', v => v + ' mol/s'),
    ...fractionIds(left, right).map(fraction),
    row('propertyPackageId', '物性包声明', v => v ?? '未声明'),
  ]
}

export function equivalentVersion(history: HistoryView, inputs: VersionInputs) {
  return history.versions.find(version => comparison(version.inputs, inputs).every(row => !row.changed))
}

export function versionLabelIssue(name: string, note: string) {
  if (Array.from(name.trim()).length > 60) return '版本名称最多 60 个字符。'
  if (Array.from(note.trim()).length > 300) return '版本说明最多 300 个字符。'
  if (/\p{Cc}/u.test(name.trim() + note.trim().replaceAll('\n', ''))) return '请移除控制字符，仅说明允许换行。'
}

export function versionIssue(history: HistoryView, name: string, note: string) {
  const problem = versionLabelIssue(name, note)
  if (problem) return problem
  const existing = equivalentVersion(history, history.current)
  if (existing) return '当前输入与 V' + existing.number + ' 相同，无需重复建版。'
}

export function versionBlock(snapshot: Snapshot) {
  const { controls, library } = snapshot
  if (!snapshot.graph || !library?.active || !library.history || snapshot.close) return '请先打开本机案例。'
  if (controls.pendingDrafts) return '请先应用或放弃规格草稿。'
  if (snapshot.package.candidateId) return '请先确认或取消物性包选择。'
  if (controls.phase !== 'idle' || !controls.saveId) return '请等待后台操作结束。'
}

export function protectWork({ controls, library }: Snapshot) {
  const active = library?.active
  return controls.dirty || (active?.differsFromBase ?? active?.differsFromV0)
}

// Follow the host's save order. Numbers here are for preview only, never command IDs.
export function protectionPreview(history: HistoryView) {
  const saved = equivalentVersion(history, history.saved)
  const current = equivalentVersion(history, history.current)
  const same = comparison(history.saved, history.current).every(row => !row.changed)
  const first = history.versions.at(-1)!.number + 1
  const rows = [{ label: same ? '上次保存和当前输入' : '上次保存', existing: saved, number: saved?.number ?? first }]
  if (!same) rows.push({ label: '当前正式输入', existing: current, number: current?.number ?? (saved ? first : first + 1) })
  return rows
}
