# mkccstatus

[ccstatusline](https://github.com/sirmalloc/ccstatusline)へのオマージュとして作った、軽量なClaude Code用ステータスラインです。

```
⎇ main | Opus 5.6 (high) | Ctx 53% used (84k ◷42m) | 5h 23% used ↻2h30m | 7d 41% used ↻3d11h
```

## 表示項目

％は消費した割合、時間は残り時間です。

| 表示 | 内容 |
| - | - |
| `𖠰 name` | gitワークツリー名（`git worktree add`で作ったワークツリーにいるときだけ） |
| `⎇ main` | gitブランチ名（detached HEADは短縮SHA） |
| `Opus 5.6 (high)` | モデル名とeffortレベル |
| `Ctx 53% used` | 自動コンパクトまでに使える量に対する使用率 |
| `(84k ◷42m)` | コンテキストのトークン数と、プロンプトキャッシュの残り時間（切れると`◷COLD`） |
| `5h 23% used ↻2h30m` | 5時間枠の使用率と、リセットまでの時間 |
| `7d 41% used ↻3d11h` | 週間枠の使用率と、リセットまでの時間 |

色は端末の16色を使うため、端末のテーマに従います。使用率は70%未満が緑、70%以上が黄、90%以上が赤です。`◷`は残り5分を切ると黄になります。

表示は常に1行です。端末の幅に収まらないときは、ブランチ名とワークツリー名を`feature/very-lo…`のように縮めます。それでも収まらなければ、末尾を`...`で切ります。

Claude Codeから値が渡されない項目は表示しません。`◷`にはClaude Code 2.1.251以降が必要です。

## インストール

[mise](https://mise.jdx.dev/)の設定に追加して、`mise install`を実行します。Linux（x64、arm64）とmacOS（Apple Silicon、Intel）のビルド済みバイナリが入ります。

```toml
[tools]
"github:miya10kei/mkccstatus" = "latest"
```

`minimum_release_age`を設定している場合、公開から日が浅い版は入りません。すぐに入れるには、このツールだけ対象から外します。

```toml
"github:miya10kei/mkccstatus" = { version = "latest", minimum_release_age = "0d" }
```

Rustがあれば、`cargo install --git https://github.com/miya10kei/mkccstatus`でも入ります。

`~/.claude/settings.json`に設定します。

```json
{
  "statusLine": {
    "type": "command",
    "command": "~/.local/share/mise/installs/github-miya10kei-mkccstatus/latest/mkccstatus",
    "refreshInterval": 10
  }
}
```

miseのshim（`~/.local/share/mise/shims/mkccstatus`）でも動きますが、実行のたびにmiseが起動します。手元の計測では、直接指定が0.5ms、0.6MBなのに対し、shim経由は11ms、34MBでした。

### zshの補完

`.zshrc`の`compinit`より後に追加します。

```sh
eval "$(mkccstatus completion zsh)"
```

## 軽さのための方針

- 通信、キャッシュファイル、常駐プロセス、会話ログの読み取りはありません。
- gitを起動せず、`.git`内のファイルを直接読みます。例外はreftable形式のリポジトリだけです。
- 表示項目と色は固定です。変えるときは`src/render.rs`を編集します。

コンテキスト使用率の計算では、Claude Codeの設定ファイルから`autoCompactEnabled`と`autoCompactWindow`だけを参照します。

## リリース

`Cargo.toml`の`version`を上げて`main`にマージすると、GitHub Actionsがビルドしてリリースを公開します。
