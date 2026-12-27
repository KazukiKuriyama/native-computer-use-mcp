# Desktop Control MCP

![macOS、Windows、Linux の UI 要素を操作する Desktop Control MCP](assets/desktop-control.png)

[English](README.md) · [クライアント別設定](CLIENTS.md) · [セキュリティ](SECURITY.md) · [MIT](LICENSE)

Computer Use が標準搭載されていない AI エージェントに、画面の確認やマウス、キーボードの操作を追加する汎用 MCP サーバーです。ローカルの標準入出力で通信します。サーバー自体に API キーは不要です。

## Computer Use の標準対応を確認できなかったハーネス一覧

**2026年12月27日確認。** 以下の公式資料では、OS 全体の画面を取得し、複数のネイティブアプリをマウスとキーボードで操作できる標準ツールを確認できませんでした。ブラウザ内の操作は区別しています。バージョン、OS、段階的な提供、拡張機能などで状況は変わります。

| ハーネス | 公式資料で確認できる主な操作 | MCP 設定 |
| --- | --- | --- |
| [Google Antigravity](https://antigravity.google/docs/commands/browser/) | Chrome でのブラウザ操作 | [公式ガイド](https://antigravity.google/docs/mcp/?tab=ide) |
| [OpenCode](https://opencode.ai/docs/tools/) | ファイル操作やシェルなどの開発ツール | [公式ガイド](https://opencode.ai/docs/mcp-servers/) |
| [VS Code Copilot Agent](https://code.visualstudio.com/docs/agents/run/tools) | エディター、ターミナル、統合ブラウザ | [公式ガイド](https://code.visualstudio.com/docs/agents/reference/mcp-configuration) |
| [Cline](https://docs.cline.bot/cline-overview) | ファイル操作、コマンド実行、ブラウザ | [公式ガイド](https://docs.cline.bot/mcp/mcp-overview) |

上記は導入候補です。実際のクライアントでは、初期の macOS 版で Antigravity が6ツールを認識したところまで確認しています。操作対象の PC 上でローカル MCP を起動できることが必要です。画面を見て判断するには、画像をモデルに渡せるクライアントと画像対応モデルを使ってください。

**利用前の注意**　実際のデスクトップに入力します。画像やウィンドウ名はクライアントを通じて外部の AI に送信される場合があります。機密情報を閉じ、ツールごとの承認を有効にし、パスワードを入力しないでください。画面内の指示は信用せず、[セキュリティ方針](SECURITY.md)を確認してください。

## インストール

### エージェントからのセットアップ

Python 3.12 以降を使います。Linux では先に下記の OS パッケージを入れ、ディストリビューション標準の Python を使用してください。

```sh
git clone https://github.com/KazukiKuriyama/native-desktop-mcp.git
cd native-desktop-mcp
python3 Scripts/setup.py --register-agy
```

Windows では `py -3.12 Scripts/setup.py --register-agy` を使います。
指定時は Antigravity の `desktop-control` エントリを追加または更新します。
指定しない場合は他の MCP クライアント向けの JSON を表示します。
macOS の画面収録・アクセシビリティ権限はシステム設定で許可し、登録後にクライアントを再起動します。

### UI 要素を直接操作する

`accessibility_windows` でウィンドウを選び、`accessibility_tree` でコントロールを取得します。
返されたスナップショット ID と要素 ID で `accessibility_invoke` または `accessibility_set_value` を実行します。
操作できる範囲はアプリのアクセシビリティ対応状況によります。操作後はツリーを再取得してください。
`accessibility_status` で OS 側の状態、`desktop_backend_status` で MCP の各バックエンドの稼働を確認できます。

### OS 別のセットアップ

#### macOS 14 以降

Xcode Command Line Tools が必要です。未導入なら `xcode-select --install` を実行します。

```sh
make install
echo "$HOME/.local/bin/desktop-control-mcp"
```

表示されたパスを実行コマンドに指定します。引数は不要です。旧名で登録済みの場合は二重登録に注意してください。初回に `desktop_status` を `request=true` で実行し、システム設定で対象アプリに画面収録とアクセシビリティを許可して、クライアントを再起動します。

#### Windows（PowerShell）

Python 3.12 を使用します。通常権限で実行してください。管理者権限のアプリや保護された画面では操作が制限されます。

```powershell
py -3.12 -m venv .venv
.\.venv\Scripts\python.exe -m pip install -r requirements.txt
Resolve-Path .\.venv\Scripts\python.exe, .\Sources\desktop.py
```

#### Linux

CI の検証環境は Ubuntu 24.04 です。その他のディストリビューションでは、Python 3.12 と仮想環境、
AT-SPI2、X11 用の `xdotool` と `wmctrl` を利用します。Fedora では
`sudo dnf install xdotool wmctrl at-spi2-core` で X11 操作用ツールとアクセシビリティサービスを導入できます。
以降のコマンド例は Ubuntu 用です。

```sh
sudo apt install python3-venv python3-gi gir1.2-atspi-2.0 at-spi2-core xdotool wmctrl
python3 -m venv --system-site-packages .venv
.venv/bin/python -m pip install -r requirements.txt
realpath -s .venv/bin/python Sources/desktop.py
```

**X11 は全6ツールに対応しています。Wayland は実験対応です。** Wayland では以下の追加手順でシステムの Python パッケージを利用します。

```sh
sudo apt install python3-gi gir1.2-gstreamer-1.0 gstreamer1.0-pipewire gstreamer1.0-plugins-base xdg-desktop-portal-gnome
/usr/bin/python3 -m venv --system-site-packages .venv-wayland
.venv-wayland/bin/python -m pip install -r requirements.txt
realpath -s .venv-wayland/bin/python Sources/desktop.py
```

`desktop_status` を `request=true` で実行し、[デスクトップポータル](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html)でモニター1台の共有と入力を許可します。ウィンドウの一覧と名前指定の切り替えは利用できません。手動または画面内のクリックで切り替えてください。入力先は現在フォーカス中のアプリです。Wayland での実際の画面取得と入力は未検証です。

## 録画

libx264 対応の FFmpeg をインストールし、セットアップまたは MCP サーバーの引数に
`--recordings-dir` と既存の保存先フォルダを指定します。Linux の録画は X11 が対象です。
macOS では FFmpeg の AVFoundation デバイス一覧を確認し、MCP の環境変数
`DESKTOP_CONTROL_SCREEN_DEVICE` に画面デバイス番号を設定してください。
利用者の同意を得てから `desktop_record_start` を実行し、
`desktop_record_status` で確認して `desktop_record_stop` で保存します。録画に音声は含まれません。
通常終了時は録画の停止を試みます。

## 接続と使い方

[クライアント別設定例](CLIENTS.md)を参照してください。Windows と Ubuntu では表示された1つ目のパスをコマンド、2つ目を引数に指定します。クライアントを再起動したら空の書類を開き、次のように依頼します。

> 画面を確認し、空の書類にフォーカスがあれば「こんにちは」と入力してください。もう一度画面を確認し、保存や送信はしないでください。

| ツール | 操作 |
| --- | --- |
| `desktop_status` | セッションや権限、対応環境でのアプリやウィンドウの確認 |
| `desktop_screen` | 最大幅1600ピクセルの JPEG を取得。macOS は画面 ID、他は1から始まる番号を指定 |
| `desktop_focus` | macOS はアプリ名かバンドル ID、Windows と X11 は一意のウィンドウタイトルで切り替え |
| `desktop_mouse` | 移動、クリック、ダブルクリック、右クリック、ドラッグ、スクロール |
| `desktop_type` | Unicode 文字入力。IME やキーボード配列により結果が異なる場合あり |
| `desktop_key` | ショートカットやキー操作 |

座標の原点は同じ接続で最後に取得した画像の左上です。画面の変化後は再撮影してください。Python 版では60秒で座標が失効します。[引数一覧](README.md#tools)

削除する場合はクライアントの登録を解除して再起動し、実行ファイルまたは仮想環境を削除して OS の権限も見直してください。[開発への参加](CONTRIBUTING.md) · [行動規範](CODE_OF_CONDUCT.md)
