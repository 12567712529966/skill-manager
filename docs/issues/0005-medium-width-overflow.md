## Parent

`docs/prd-workbench-usability-slice.md`

## Severity

P2 — reviewer1 裁定非阻塞，不影响主干合入。

## Background

Workbench 两栏布局使用 CSS Grid：

```css
.layout {
  grid-template-columns: minmax(620px, 1.4fr) minmax(360px, 0.8fr);
}
@media (max-width: 980px) {
  .layout { grid-template-columns: minmax(0, 1fr); }
}
```

listPanel 最小宽度 620px + detailPanel 最小宽度 360px + grid gap 16px + main
padding 48px = **1044px**。当前窄屏断点设在 980px，导致 981–1043px 区间内两
栏仍然并存但无法同时满足各自最小宽度，`.tableWrap` 出现横向滚动条。

## Reproduction

1. 将浏览器窗口宽度调至 **1024px**（iPad Pro 11" 横屏、部分小屏笔记本）
2. 打开 Web UI，确认 viewport 宽度在 981–1043 之间
3. 观察 `.tableWrap` 或 `body` 出现水平滚动条
4. 切换到 980px 以下恢复正常（单栏布局）
5. 切换到 1044px 以上也正常（两栏充分容纳）

## Impact

- 受影响宽度区间约 **63px**，占常见桌面分辨率的边缘区间
- 受影响设备：iPad Pro 11" 横屏（1024px）、旧款小屏笔记本、非全屏窗口用户
- 不影响 < 980px（已正确切换单栏）
- 不影响 ≥ 1044px（两栏正常容纳）
- 仅横向滚动，无内容遮挡或功能不可用

## Acceptance Criteria

- [ ] 981–1043px 区间内 `body` 无横向滚动条
- [ ] 1044px 及以上保持两栏布局不变
- [ ] 980px 及以下保持单栏布局不变
- [ ] 两栏布局下 listPanel 仍可完整展示表头 6 列
- [ ] `npm run build` 通过

## Recommended Fix

### 方案 A（最小改动，推荐）

将断点从 980 提高到 1050，使单栏切换发生在两栏最小宽度无法满足之前：

```css
@media (max-width: 1050px) {
  .layout { grid-template-columns: minmax(0, 1fr); }
}
```

同时将第二个 `@media (max-width: 980px)` 块（当前 `styles.css` 中作用于
`.actionBarRow`、`.exportPanel form` 等处）合并到同一断点 1050px，避免
981–1049 区间部分样式未应用。

合并后 media block 结构：

```css
@media (max-width: 1050px) {
  main { padding: 16px; }
  .layout { grid-template-columns: minmax(0, 1fr); }
  .topbar { align-items: stretch; flex-direction: column; }
  .detailGrid { grid-template-columns: 1fr 1fr; }
  .projectGrid { grid-template-columns: 1fr; }
  .actionBarRow { flex-direction: column; align-items: stretch; }
  .actionBarRow form { flex-wrap: wrap; }
  .actionBarRow form input { width: 100%; }
  .exportPanel form { flex-direction: column; align-items: stretch; }
  .exportPanel form input { width: 100%; }
}

@media (max-width: 620px) {
  .filters { flex-direction: column; align-items: stretch; }
  .filterInput { width: 100%; }
  .detailGrid { grid-template-columns: 1fr; }
}
```

### 方案 B（仅改 min 值，不推荐）

缩小列最小宽度以降低两栏总需求：

```css
grid-template-columns: minmax(520px, 1.4fr) minmax(280px, 0.8fr);
/* 520 + 280 + 16 + 48 = 864px，留有 116px 余量到 980px 断点 */
```

代价：detailPanel 在 980–1043px 区间过窄，可能影响 `.detailGrid` 三列布局。

## Non-Goals

- 不改变 620px 以下移动端布局
- 不引入第三个独立断点
- 不调整表格列宽分配比例
- 不修改 PRD 或后端代码
