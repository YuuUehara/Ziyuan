# 文档目录

初次使用先看[使用指南](guide.md)；译书与本地文本工作台操作集中查阅[翰林院译书指南](novel-translation.md)，再按需配合[译文记忆与参考选用](memory.md)与[作品更新提醒](subscriptions.md)。

发布进度与验证记录见[验收归档](#验收记录历史归档)及 [1.59.0 验收记录](acceptance/1.59.0.md)，已公开发布的二进制包以 [GitHub Releases](https://github.com/YuuUehara/Ziyuan/releases) 为准，各版变化见 [CHANGELOG](../CHANGELOG.md)。

## 使用指南

| 文档 | 内容 |
| --- | --- |
| [使用指南](guide.md) | 命令行、Web 奉天门与紫禁城终端界面、模型配置与治政流程 |
| [翰林院译书指南](novel-translation.md) | 原文导入与整本分块、手工译稿与标记编辑、模型译校、资料勘校、版本快照、检索通读、备份与成稿回填导出 |
| [译文记忆与参考选用](memory.md) | 本地与授权远程建库、检索与主动选用参考 |
| [作品更新提醒](subscriptions.md) | 关注 syosetu、Kakuyomu 与通用 HTTPS RSS/Atom Feed 更新与新章节自动入队（不下载正文） |
| [DAG 排程速查](dag.md) | 拆分任务与自定义依赖排程 |

## 架构、约定与发布

| 文档 | 内容 |
| --- | --- |
| [稳定性约定](stability.md) | 对外冻结接口、兼容边界与内部非冻结范围 |
| [体系结构](architecture.md) | 分层架构、事件簿与权限边界 |
| [ADR-0001：Windows 号舍](adr/0001-windows-sandbox.md) | Windows 原生号舍政策、W2 生产边界与 W3 规划 |
| [路线图](roadmap.md) | 已完成能力概览与后续非承诺议题 |
| [发布指南](releasing.md) | 标签发布、四平台打包验收与 crates.io 可信发布 |

## 验收记录（历史归档）

每份归档只记录当时实际执行过的检查范围与未测事项；历史版本结果不代替当前源码检查。

- [1.59.0](acceptance/1.59.0.md)
- [1.58.1](acceptance/1.58.1.md)
- [1.58.0](acceptance/1.58.0.md)
- [1.57.0](acceptance/1.57.0.md)
- [1.56.0](acceptance/1.56.0.md)
- [1.55.0](acceptance/1.55.0.md)
- [1.54.0](acceptance/1.54.0.md)
- [1.53.0](acceptance/1.53.0.md)
- [1.52.0](acceptance/1.52.0.md)
- [1.51.0](acceptance/1.51.0.md)
- [1.50.0](acceptance/1.50.0.md)
- [1.49.1](acceptance/1.49.1.md)
- [1.49.0](acceptance/1.49.0.md)
- [1.48.0](acceptance/1.48.0.md)
- [1.47.1](acceptance/1.47.1.md)
- [1.47.0](acceptance/1.47.0.md)
- [1.46.0](acceptance/1.46.0.md)
- [1.45.1](acceptance/1.45.1.md)
- [1.45.0](acceptance/1.45.0.md)
- [1.44.0](acceptance/1.44.0.md)
- [1.43.0](acceptance/1.43.0.md)
- [1.42.0](acceptance/1.42.0.md)
- [1.41.0](acceptance/1.41.0.md)
- [1.40.0](acceptance/1.40.0.md)
- [1.39.0](acceptance/1.39.0.md)
- [1.38.0](acceptance/1.38.0.md)
- [1.37.0](acceptance/1.37.0.md)
- [1.36.0](acceptance/1.36.0.md)
- [1.35.0](acceptance/1.35.0.md)
- [1.34.0](acceptance/1.34.0.md)
- [1.33.0](acceptance/1.33.0.md)
- [1.32.0](acceptance/1.32.0.md)
- [1.31.2](acceptance/1.31.2.md)
- [1.31.1](acceptance/1.31.1.md)
- [1.31.0](acceptance/1.31.0.md)
- [1.30.0](acceptance/1.30.0.md)
- [1.29.0](acceptance/1.29.0.md)
- [1.28.0](acceptance/1.28.0.md)
- [1.27.0](acceptance/1.27.0.md)
- [1.26.0](acceptance/1.26.0.md)
- [1.25.0](acceptance/1.25.0.md)
- [1.24.0](acceptance/1.24.0.md)
- [1.23.0](acceptance/1.23.0.md)
- [1.22.0](acceptance/1.22.0.md)
- [1.21.0](acceptance/1.21.0.md)
- [1.20.0](acceptance/1.20.0.md)
- [1.19.0](acceptance/1.19.0.md)
- [1.18.0](acceptance/1.18.0.md)
- [1.17.0](acceptance/1.17.0.md)
- [1.16.1](acceptance/1.16.1.md)
- [1.16.0](acceptance/1.16.0.md)
- [1.15.5](acceptance/1.15.5.md)
- [1.15.4](acceptance/1.15.4.md)
- [1.15.3](acceptance/1.15.3.md)
- [1.15.2](acceptance/1.15.2.md)
- [1.15.1](acceptance/1.15.1.md)
- [1.15.0](acceptance/1.15.0.md)
- [1.14.1](acceptance/1.14.1.md)
- [1.14.0](acceptance/1.14.0.md)
- [1.13.1](acceptance/1.13.1.md)
- [1.13.0](acceptance/1.13.0.md)
- [1.12.0](acceptance/1.12.0.md)
- [1.11.0](acceptance/1.11.0.md)
- [1.10.0](acceptance/1.10.0.md)
- [1.9.0](acceptance/1.9.0.md)
- [1.8.0](acceptance/1.8.0.md)
- [1.7.0](acceptance/1.7.0.md)
- [1.6.0](acceptance/1.6.0.md)
- [1.5.x（1.5.0–1.5.3）](acceptance/1.5.x.md)
- [1.4.1](acceptance/1.4.1.md)
- [1.4.0 汇总](acceptance/1.4.0.md)
- [1.4 第一批](acceptance/1.4-first-batch.md)
- [1.4 第三批 3A](acceptance/1.4-third-batch-3a.md)、[3B](acceptance/1.4-third-batch-3b.md)、[3C](acceptance/1.4-third-batch-3c.md)
- [1.3.0](acceptance/1.3.0.md)
- [1.2.3](acceptance/1.2.3.md)
- [1.2.2](acceptance/1.2.2.md)
- [1.2.2 临时租约可行性报告](acceptance/1.2.2-temp-lease-feasibility.md)
- [1.2.1](acceptance/1.2.1.md)
- [1.2.0](acceptance/1.2.0.md)
- [1.1.0](acceptance/1.1.0.md)
- [1.0.0-rc.4 发布包](acceptance/1.0.0-rc.4.md)
- [1.0.0-rc.2](acceptance/1.0.0-rc.2.md)
- [1.0.0-rc.1 验收清单](acceptance/1.0.0-rc.1.md)
