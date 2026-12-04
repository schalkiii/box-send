# 软件改进报告（2026-12-04 r2，测试分支）

范围：`audiences` 只读预览接入和 `[mediainfo]` 改写的测试补强。只走测试分支，不改功能设计；功能代码改动见本轮提交。

## 一、测试基线

- 改动前：Rust 全 workspace **863** 条（核心库 742）。
- 改动后：Rust 全 workspace **864** 条（核心库 743）。
- Python 维护脚本 81 条不变。
- `cargo fmt --all -- --check` 通过；`cargo clippy --workspace --all-targets -- -D warnings` 通过，仅第三方 `proc-macro-error2 v2.0.1` future-incompat 提示。

## 二、覆盖率缺口分析

| 模块 | 已有覆盖 | 量化缺口 | 处理 |
| --- | --- | --- | --- |
| `reseed/upload_preview.rs` | 端点默认路径、按钮 `data-preview-endpoint` 覆盖、无预览脚本返回空；候选区拦截；error 拦截、warn 不拦、`ok=false` 不拦 | 3 条单测覆盖 3 个公开函数；`checks` 非数组、空文本、HTTP 非 2xx 由调用方路径覆盖，模块内不重复 | 不需要新增 |
| `reseed/upload.rs` | 候选区在正式 POST 前拦；error 在正式 POST 前拦 | 缺“预览服务自身失败仍提交正式种子”的回归，属于高风险误挡路径 | 新增 1 条 mock 站点测试 |
| `reseed/form.rs` | audiences 最终简介把 `[code]` 改成 `[mediainfo]`；LuckPT 仍用 `[code]` | 没有反向证明其他站被误改，现有断言已同时检查 LuckPT，缺口为 0 | 不需要新增 |
| `reseed/tests.rs` mock 服务器 | 直接检查 POST 次数和请求路径 | 缺“预览失败后第二次 POST 落到 `/takeupload.php`”的路径断言 | 在新增测试里补 |

量化结论：本轮核心库测试从 742 增至 743，新增 1 条；加上本轮早先已加的 6 条（预览模块 3 条、候选/error 2 条、audiences 标签 1 条），本轮累计新增 7 条，全 workspace 从 857 基线增至 864。

## 三、新增用例

### `official_preview_service_failure_continues_to_takeupload`

- 测试目标：预览端点返回 `ok=false` 时，只把它当预览服务失败，不能挡住正式发布。
- 输入构造：mock 站点 `POST /upload_preview.php` 返回 `{"ok":false,"message":"预览服务暂不可用"}`；`POST /takeupload.php` 返回 200 `posted`；`PreparedUpload.form_html` 带 `upload-preview.js`。
- 预期检查点：`submit_upload` 返回 `Ok` 且 `uncertain=true`；`server.post_count() == 2`；请求列表包含 `POST /takeupload.php`。

## 四、结果

| 用例 | 状态 |
| --- | --- |
| `reseed::tests::official_preview_candidate_blocks_before_takeupload` | 通过 |
| `reseed::tests::official_preview_error_blocks_before_takeupload` | 通过 |
| `reseed::tests::official_preview_service_failure_continues_to_takeupload` | 通过 |
| `reseed::upload_preview::tests::endpoint_uses_trigger_override_and_default` | 通过 |
| `reseed::upload_preview::tests::candidate_preview_blocks_with_site_evidence` | 通过 |
| `reseed::upload_preview::tests::preview_error_blocks_but_plain_warning_does_not` | 通过 |
| `reseed::tests::audiences_uses_mediainfo_bbcode_tag` | 通过 |

全量结果：`cargo test --workspace` **864 通过、0 失败**；`cargo test -p bsend --lib official_preview` 3 条通过。

## 五、golden 与 fuzzing

- 本轮没有复杂数值计算，不适用独立 golden 参考实现；预览 JSON 解析用固定站点回包做逐字段断言（`ok`、`checks`、`file.info_hash`），不是“跑通即通过”。
- 预览请求是单次外部 POST，不适合随机/模糊测试；mock 测试限定在合法 JSON 和固定路径内，没有引入随机种子。
- 真实端点只做只读探测：带与不带 `X-Requested-With` 都返回 `application/json`，确认 Rust 的 `post_upload` 不加该头也能拿到 JSON；未把真实站点放进 CI。

## 六、剩余缺口

- 本机 Windows GNU 工具链不能跑 `cargo llvm-cov`，行覆盖率以 CI 的 77% 门槛为准；本轮没有新增可本地量化的行覆盖数字。
- `endpoint` 的 `data-preview-endpoint` 只测了双引号写法，单引号/无引号未覆盖；真实 audiences 按钮没有该属性，不影响当前站。
- 预览端点真实调用仍靠人工只读回放，没有 CI 网络测试；这是有意的，避免 CI 依赖站点登录态和 Turnstile。
