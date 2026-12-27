# mkccstatus

[ccstatusline](https://github.com/sirmalloc/ccstatusline)へのオマージュとして作った、軽量なClaude Code用ステータスラインです。

```
𖠰 main | ⎇ main | Opus 5.6 (high) | Ctx(u) Used: 52.6% | Ctx: 84.2k
5h: 23.5% | Reset: 2hr 30m | Weekly: 41.2% | Weekly Reset: 3d 11hr 20m | Cache: 42m
```

## 表示項目

| 表示 | 内容 |
| - | - |
| `𖠰` | gitワークツリー名（メインは`main`） |
| `⎇` | gitブランチ名（detached HEADは短縮SHA） |
| `Opus 5.6 (high)` | モデル名とeffortレベル |
| `Ctx(u) Used` | 自動コンパクトまでに使える量に対するコンテキスト使用率 |
| `Ctx` | コンテキストのトークン数 |
| `5h` / `Reset` | 5時間枠の使用率とリセットまでの時間 |
| `Weekly` / `Weekly Reset` | 週間枠の使用率とリセットまでの時間 |
| `Cache` | プロンプトキャッシュの残り時間（切れると`COLD`） |

Claude Codeから値が渡されない項目は表示しません。`Cache`にはClaude Code 2.1.251以降が必要です。

## インストール

```sh
cargo install --git https://github.com/miya10kei/mkccstatus
```

`~/.claude/settings.json`に設定します。

```json
{
  "statusLine": {
    "type": "command",
    "command": "~/.cargo/bin/mkccstatus",
    "refreshInterval": 10
  }
}
```

## 軽さのための方針

- 通信、キャッシュファイル、常駐プロセス、会話ログの読み取りはありません。
- gitを起動せず、`.git`内のファイルを直接読みます。例外はreftable形式のリポジトリだけです。
- 表示項目と色は固定です。変えるときは`src/render.rs`を編集します。

コンテキスト使用率の計算では、Claude Codeの設定ファイルから`autoCompactEnabled`と`autoCompactWindow`だけを参照します。
