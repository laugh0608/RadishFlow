import type { Phase, Snapshot } from './protocol.ts'
import { checkLabels } from './preflightProtocol.ts'

export const phases: Record<Phase, string> = {
  idle: '就绪', picking: '正在选择', checking: '检查物性包', confirming: '确认物性包',
  opening: '正在打开', solving: '正在计算', verifying: '接收前复核物性包', draining: '等待上次任务结束',
  saving: '保存中', closed: '已关闭',
}

export function unsaved(c: Snapshot['controls'], queuedView = false) {
  const layout = c.layout?.dirty || queuedView
  if (layout && c.dirty) return '工程和布局未保存'
  if (layout) return '布局未保存'
  if (c.dirty) return '有未保存修改'
}

export function workbenchStatus(snapshot: Snapshot) {
  const { controls: c, package: { bound, candidate }, result, issue } = snapshot
  const cancelling = c.phase === 'draining' && c.mode === 'paused'
  const confirmation = c.basis ? '确认并应用' : c.reviewingSaved || c.mode === 'paused' ? '确认物性包' : '确认并计算'
  const mode = c.mode === 'auto' ? '自动计算' : c.mode === 'paused' ? '已暂停' : '检查输入'
  function status() {
    if (cancelling) return '正在取消 · 回收结束后可手动恢复'
    if (c.phase !== 'idle') return phases[c.phase]
    if (snapshot.library?.active?.authoring) {
      const prefix = c.reviewingSaved ? '查阅中 · ' : ''
      if (c.basis && !c.pendingDrafts) {
        if (candidate) return prefix + '请确认物性包与组分'
        if (bound && c.basis.reviews.length) return prefix + c.basis.reviews.length + ' 股进料待复核'
        if (snapshot.graph?.propertyPackageId && !bound) return prefix + '待补全 · 请重新确认内置物性包'
        if (bound && !snapshot.graph?.components.length) return prefix + '待补全 · 请选择工程组分'
      }
      if (c.pendingDrafts) return prefix + '请先应用或放弃草稿' + (result ? ' · 结果仅含已应用规格' : '')
      if (c.preflight?.status === 'ready') {
        if (result) return mode + ' · 已复核'
        if (c.canResume) return prefix + '点击「恢复自动计算」开始复算'
        if (issue) return mode + ' · 请先修正输入'
        return mode + ' · 预检就绪'
      }
      return prefix + '流程' + checkLabels[c.preflight?.status ?? 'missing'] + ' · 查看预检清单'
    }
    if (c.reviewingSaved) {
      if (c.pendingDrafts) return '查阅中 · 请先应用或放弃草稿'
      if (candidate) return '查阅中 · 待确认物性包'
      if (!bound) return '查阅中 · 请选择工作副本的物性包'
      return c.canResume ? '查阅中 · 点击「恢复自动计算」开始复算' : '查阅中 · 请检查输入'
    }
    if (issue?.code === 'studio.pr76.basis_required') return issue.message
    if (result) return mode + ' · 已复核'
    return bound ? mode : '待绑定物性包'
  }
  return { cancelling, confirmation, status: status() }
}
